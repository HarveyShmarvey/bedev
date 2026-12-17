//! Reading a project's statements into a [`Project`].

use bedev_math::{P3, V3};
use bedev_ops::{Cutting, Direction};
use bedev_path::ToolId;
use bedev_stock::{Blank, Stock};
use bedev_surface::Region;
use bedev_tool::{Kind, Tool};

use crate::text::{numbers, statements, Body, Statement};
use crate::{
    Curve, Cut, Fault, Field, Frame, Line, NamedTool, Placed, Project, ProjectError, Run, Setup,
    Surface, Value,
};

/// How far a frame's direction may be from square to its normal, as the
/// cosine of the angle between them.
const SQUARE_EPS: f64 = 1e-6;

/// Everything read so far.
#[derive(Default)]
struct Reading {
    units: bool,
    machine: Option<String>,
    stock: Option<Blank>,
    tools: Vec<NamedTool>,
    setups: Vec<Setup>,
    frames: Vec<Frame>,
    curves: Vec<Curve>,
    surfaces: Vec<Surface>,
    runs: Vec<Run>,
}

fn fail<T>(line: usize, fault: Fault) -> Result<T, ProjectError> {
    Err(ProjectError { line, fault })
}

/// The words between a statement's first word and its bracket, which
/// must be this many.
fn words<'a, const N: usize>(
    s: &'a Statement,
    way: &'static str,
) -> Result<[&'a str; N], ProjectError> {
    let found: Vec<&str> = s.rest.split_whitespace().collect();
    match <[&str; N]>::try_from(found) {
        Ok(words) => Ok(words),
        Err(_) => fail(s.line, Fault::Written(way)),
    }
}

/// A statement's bracket, which it must have.
fn bracket(s: &mut Statement, way: &'static str) -> Result<Body, ProjectError> {
    match s.body.take() {
        Some(body) => Ok(body),
        None => fail(s.line, Fault::Written(way)),
    }
}

/// What stands between quotes, if the text is quoted and nothing else.
fn quoted(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains('"')).then_some(inner)
}

/// The place in a list of the thing a field names.
fn named<T>(
    body: &mut Body,
    line: usize,
    field: &'static str,
    what: &'static str,
    list: &[T],
    name: impl Fn(&T) -> &str,
) -> Result<usize, ProjectError> {
    let (at, wanted) = body.need(line, field)?;
    match list.iter().position(|item| name(item) == wanted) {
        Some(found) => Ok(found),
        None => fail(
            at,
            Fault::NoSuch {
                what,
                name: wanted.to_string(),
            },
        ),
    }
}

/// Refuses a name already given to something of the same kind.
fn fresh<T>(
    line: usize,
    new: &str,
    list: &[T],
    name: impl Fn(&T) -> &str,
) -> Result<(), ProjectError> {
    if list.iter().any(|item| name(item) == new) {
        return fail(line, Fault::Named(new.to_string()));
    }
    Ok(())
}

impl Reading {
    fn units(&mut self, s: &Statement) -> Result<(), ProjectError> {
        const WAY: &str = "units mm";
        if s.body.is_some() {
            return fail(s.line, Fault::Written(WAY));
        }
        if std::mem::replace(&mut self.units, true) {
            return fail(s.line, Fault::Twice("units".to_string()));
        }
        match s.rest.as_str() {
            "mm" => Ok(()),
            "inch" => fail(s.line, Fault::NotRead("inch".to_string())),
            _ => fail(s.line, Fault::Written(WAY)),
        }
    }

    fn machine(&mut self, s: &Statement) -> Result<(), ProjectError> {
        const WAY: &str = "machine \"file\"";
        let name = match quoted(&s.rest) {
            Some(name) if s.body.is_none() && !name.is_empty() => name,
            _ => return fail(s.line, Fault::Written(WAY)),
        };
        if self.machine.replace(name.to_string()).is_some() {
            return fail(s.line, Fault::Twice("machine".to_string()));
        }
        Ok(())
    }

    fn stock(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        const WAY: &str = "stock Box(w=, l=, h=, x=, y=, z=)";
        let [kind] = words(s, WAY)?;
        if matches!(kind, "Cylinder" | "Profile") {
            return fail(s.line, Fault::NotRead(kind.to_string()));
        }
        if kind != "Box" {
            return fail(s.line, Fault::Written(WAY));
        }
        let mut body = bracket(s, WAY)?;
        let mut size = |name| body.need_number(s.line, name);
        let (w, l, h) = (size("w")?, size("l")?, size("h")?);
        let (x, y, z) = (size("x")?, size("y")?, size("z")?);
        body.done(false)?;
        // The box hangs from its top, which is at `z`.
        let blank = Blank::Box {
            min: P3::new(x, y, z - h),
            max: P3::new(x + w, y + l, z),
        };
        // Whether the blank has volume does not depend on the size of the
        // stock's cells, so the stock is made with the fewest there are.
        if let Err(e) = Stock::new(blank.clone(), Some(f64::MAX)) {
            return fail(s.line, Fault::Stock(e));
        }
        if self.stock.replace(blank).is_some() {
            return fail(s.line, Fault::Twice("stock".to_string()));
        }
        Ok(())
    }

    fn tool(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        const WAY: &str = "tool T1 Kind(dia=, ...)";
        let [name, kind] = words(s, WAY)?;
        let number = name
            .strip_prefix('T')
            .filter(|digits| !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
            .and_then(|digits| digits.parse::<u32>().ok());
        let Some(number) = number else {
            return fail(s.line, Fault::ToolName(name.to_string()));
        };
        fresh(s.line, name, &self.tools, |t| &t.name)?;
        let kind = match kind {
            "Endmill" => Kind::Endmill,
            "Ballmill" => Kind::Ballmill,
            "Drill" => Kind::Drill,
            "TSlotCutter" => Kind::TSlotCutter,
            "FormTool" | "CornerRounder" | "ChamferMill" => {
                return fail(s.line, Fault::NotRead(kind.to_string()))
            }
            _ => return fail(s.line, Fault::Written(WAY)),
        };
        let name = name.to_string();
        let mut body = bracket(s, WAY)?;
        let mut tool = Tool::new(kind, body.need_number(s.line, "dia")?);
        tool.flute_len = body.number("flute_len")?;
        tool.shank_dia = body.number("shank_dia")?;
        tool.neck_dia = body.number("neck_dia")?;
        tool.neck_len = body.number("neck_len")?;
        tool.stickout = body.number("stickout")?;
        tool.gauge_len = body.number("gauge_len")?;
        tool.holder_nose_dia = body.number("holder_nose_dia")?;
        tool.holder_nose_len = body.number("holder_nose_len")?;
        tool.holder_body_dia = body.number("holder_body_dia")?;
        if let Some((line, text)) = body.take("holder") {
            match quoted(text) {
                Some(holder) => tool.holder = Some(holder.to_string()),
                None => return fail(line, Fault::Value("holder")),
            }
        }
        if let Some((line, text)) = body.take("flute_count") {
            match text.parse::<usize>() {
                Ok(count) => tool.flute_count = Some(count),
                Err(_) => return fail(line, Fault::Value("flute_count")),
            }
        }
        body.done(false)?;
        if let Err(e) = tool.check() {
            return fail(s.line, Fault::Tool(e));
        }
        self.tools.push(NamedTool {
            name,
            id: ToolId(number),
            tool,
        });
        Ok(())
    }

    fn setup(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        const WAY: &str = "setup Name(offset=, sits=x y z)";
        let [name] = words(s, WAY)?;
        fresh(s.line, name, &self.setups, |t| &t.name)?;
        if !self.setups.is_empty() {
            return fail(s.line, Fault::NotRead("a second setup".to_string()));
        }
        let name = name.to_string();
        let mut body = bracket(s, WAY)?;
        let (at, offset) = body.need(s.line, "offset")?;
        if offset.is_empty() || offset.contains(char::is_whitespace) {
            return fail(at, Fault::Value("offset"));
        }
        let offset = offset.to_string();
        let [x, y, z] = body.need_triple(s.line, "sits")?;
        body.done(false)?;
        self.setups.push(Setup {
            name,
            offset,
            sits: P3::new(x, y, z),
        });
        Ok(())
    }

    fn frame(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        const WAY: &str = "frame Name(origin=x y z, normal=x y z, u=x y z)";
        let [name] = words(s, WAY)?;
        fresh(s.line, name, &self.frames, |t| &t.name)?;
        let name = name.to_string();
        let mut body = bracket(s, WAY)?;
        let [x, y, z] = body.need_triple(s.line, "origin")?;
        let direction = |[x, y, z]: [f64; 3]| V3::new(x, y, z).unit();
        let normal = direction(body.need_triple(s.line, "normal")?);
        let u = direction(body.need_triple(s.line, "u")?);
        body.done(false)?;
        let (Some(normal), Some(u)) = (normal, u) else {
            return fail(s.line, Fault::Frame);
        };
        if normal.dot(u).abs() > SQUARE_EPS {
            return fail(s.line, Fault::Frame);
        }
        // What is left of the direction once it is square to the normal.
        let Some(u) = (u - normal * normal.dot(u)).unit() else {
            return fail(s.line, Fault::Frame);
        };
        self.frames.push(Frame {
            name,
            origin: P3::new(x, y, z),
            normal,
            u,
        });
        Ok(())
    }

    fn curve(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        const WAY: &str = "curve Name Loop(frame=, then a row `u v` for each corner)";
        let [name, kind] = words(s, WAY)?;
        fresh(s.line, name, &self.curves, |t| &t.name)?;
        if matches!(kind, "Arc" | "Spline") {
            return fail(s.line, Fault::NotRead(kind.to_string()));
        }
        if kind != "Loop" {
            return fail(s.line, Fault::Written(WAY));
        }
        let name = name.to_string();
        let mut body = bracket(s, WAY)?;
        let frame = named(&mut body, s.line, "frame", "frame", &self.frames, |f| {
            &f.name
        })?;
        body.done(true)?;
        let mut corners = Vec::with_capacity(body.rows.len());
        for row in &body.rows {
            match numbers::<2>(&row.text) {
                Some(corner) => corners.push(corner),
                None => return fail(row.line, Fault::Row(row.text.clone())),
            }
        }
        self.curves.push(Curve {
            name,
            frame,
            corners,
        });
        Ok(())
    }

    fn surface(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        const WAY: &str = "surface Name Region(loop=)";
        let [name, kind] = words(s, WAY)?;
        fresh(s.line, name, &self.surfaces, |t| &t.name)?;
        if matches!(kind, "Extrude" | "Revolve" | "Patch" | "Face") {
            return fail(s.line, Fault::NotRead(kind.to_string()));
        }
        if kind != "Region" {
            return fail(s.line, Fault::Written(WAY));
        }
        let name = name.to_string();
        let mut body = bracket(s, WAY)?;
        let curve = named(&mut body, s.line, "loop", "curve", &self.curves, |l| {
            &l.name
        })?;
        body.done(false)?;
        let drawn = &self.curves[curve];
        let frame = &self.frames[drawn.frame];
        match Region::new(frame.origin, frame.u, frame.v(), drawn.corners.clone()) {
            Ok(region) => self.surfaces.push(Surface {
                name,
                curve,
                region,
            }),
            Err(e) => return fail(s.line, Fault::Region(e)),
        }
        Ok(())
    }

    fn run(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        const WAY: &str = "run Face(...) or run Pocket(...)";
        let [kind] = words(s, WAY)?;
        if !matches!(kind, "Face" | "Pocket") {
            return fail(s.line, Fault::Written(WAY));
        }
        let pocket = kind == "Pocket";
        let line = s.line;
        let mut body = bracket(s, WAY)?;
        let setup = named(&mut body, line, "setup", "setup", &self.setups, |t| &t.name)?;
        let tool = named(&mut body, line, "tool", "tool", &self.tools, |t| &t.name)?;
        let mut surface = |field| {
            named(&mut body, line, field, "surface", &self.surfaces, |t| {
                &t.name
            })
        };
        let cut = if pocket {
            let floor = surface("floor")?;
            let direction = match body.need(line, "direction")? {
                (_, "climb") => Direction::Climb,
                (_, "conventional") => Direction::Conventional,
                (at, _) => return fail(at, Fault::Value("direction")),
            };
            Cut::Pocket { floor, direction }
        } else {
            Cut::Face { on: surface("on")? }
        };
        let how = Cutting {
            stepover: body.need_number(line, "stepover")?,
            feed: body.need_number(line, "feed")?,
            plunge: body.need_number(line, "plunge")?,
            lift: body.need_number(line, "lift")?,
        };
        let spindle = body.need_number(line, "spindle")?;
        let coolant = match body.need(line, "coolant")? {
            (_, "on") => true,
            (_, "off") => false,
            (at, _) => return fail(at, Fault::Value("coolant")),
        };
        body.done(false)?;
        self.runs.push(Run {
            line,
            setup,
            tool,
            cut,
            how,
            spindle,
            coolant,
        });
        Ok(())
    }
}

/// The kind of line a statement's first word makes it.
fn kind(word: &str) -> Option<Line> {
    Some(match word {
        "units" => Line::Units,
        "machine" => Line::Machine,
        "stock" => Line::Stock,
        "tool" => Line::Tool,
        "setup" => Line::Setup,
        "frame" => Line::Frame,
        "curve" => Line::Curve,
        "surface" => Line::Surface,
        "run" => Line::Run,
        _ => return None,
    })
}

/// A piece of the text as a value.
fn value((text, at): (&str, std::ops::Range<usize>)) -> Value {
    Value {
        text: text.to_string(),
        at,
    }
}

/// Where a statement stands and what it says, before any of it is
/// understood. `index` is how many statements of its kind stand above it.
fn place(kind: Line, index: usize, s: &Statement) -> Placed {
    let mut words = s.words().map(value);
    // A statement that is named has its name before its kind word, or
    // alone. One with no bracket has one value.
    let (name, said, whole) = match kind {
        Line::Units | Line::Machine => (None, None, s.body.is_none()),
        Line::Stock | Line::Run => (None, words.next(), false),
        Line::Setup | Line::Frame => (words.next(), None, false),
        Line::Tool | Line::Curve | Line::Surface => (words.next(), words.next(), false),
    };
    let fields = s.body.iter().flat_map(|body| body.fields());
    let rows = s.body.iter().flat_map(|body| &body.rows);
    Placed {
        line: kind,
        name: name.map(|n| n.text),
        first: s.line,
        last: s.last,
        index,
        kind: said,
        value: whole.then(|| value((&s.rest, s.rest_at.clone()))),
        fields: fields
            .map(|(name, text, at)| Field {
                name: name.to_string(),
                value: value((text, at)),
            })
            .collect(),
        rows: rows.map(|row| value((&row.text, row.at.clone()))).collect(),
    }
}

/// Cuts a project's text into its statements, each with its kind and
/// where it stands, in the order they are written.
pub(crate) fn placed(text: &str) -> Result<Vec<(Statement, Placed)>, ProjectError> {
    let mut found = Vec::new();
    // How many statements of each kind there are so far.
    let mut counts = [0usize; Line::Run as usize + 1];
    for s in statements(text)? {
        let Some(kind) = kind(&s.word) else {
            return fail(s.line, Fault::Line(s.word));
        };
        let index = counts[kind as usize];
        counts[kind as usize] += 1;
        let placed = place(kind, index, &s);
        found.push((s, placed));
    }
    Ok(found)
}

/// Reads a project's text.
pub(crate) fn project(text: &str) -> Result<Project, ProjectError> {
    let mut found = Vec::new();
    let mut placed = Vec::new();
    for (s, at) in self::placed(text)? {
        found.push((at.line, s));
        placed.push(at);
    }
    // A name may be used above the statement that declares it, so what
    // is named is read before what names it. Statements of one kind stay
    // in the order they are written.
    found.sort_by_key(|(kind, _)| *kind);
    let mut reading = Reading::default();
    for (kind, mut s) in found {
        match kind {
            Line::Units => reading.units(&s)?,
            Line::Machine => reading.machine(&s)?,
            Line::Stock => reading.stock(&mut s)?,
            Line::Tool => reading.tool(&mut s)?,
            Line::Setup => reading.setup(&mut s)?,
            Line::Frame => reading.frame(&mut s)?,
            Line::Curve => reading.curve(&mut s)?,
            Line::Surface => reading.surface(&mut s)?,
            Line::Run => reading.run(&mut s)?,
        }
    }
    let end = text.lines().count().max(1);
    if !reading.units {
        return fail(end, Fault::Lacks("units"));
    }
    let Some(stock) = reading.stock else {
        return fail(end, Fault::Lacks("stock"));
    };
    Ok(Project {
        machine: reading.machine,
        stock,
        tools: reading.tools,
        setups: reading.setups,
        frames: reading.frames,
        curves: reading.curves,
        surfaces: reading.surfaces,
        runs: reading.runs,
        statements: placed,
    })
}
