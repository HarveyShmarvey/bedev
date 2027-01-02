//! Reading a project's statements into a [`Project`].

use bedev_math::{Portable, P3, V3};
use bedev_ops::{tap_feed, Entry, Pass, Peck, SpotTo};
use bedev_path::ToolId;
use bedev_stock::Blank;
use bedev_surface::{
    BoundError, Break, Drawing, Edge, Extrude, ExtrudeError, IslandError, Region, RegionError,
    Ruled, RuledError,
};
use bedev_tool::{Chamfer, Kind, Rounder, Tool};

use crate::given::{has_arc, may_point, within, APART, PECKED, SPOT_DEEP, TURNED};
use crate::takes::{
    chosen, Skips, COOLANTS, DIRECTIONS, ENTRIES, HEADERS, RESTATES, SIDES, SKIPS, WEARS,
};
use crate::text::Of;
use crate::text::{number, numbers, swapped, versioned, Body, Declared, Old, Statement, Swaps};
use crate::{
    wrong_kind, Approach, Bounded, Curve, Cut, Fault, Field, Fixture, Frame, Islanded, Line,
    NamedTool, Placed, Pointed, Project, ProjectError, Run, Setup, Surface, SurfaceKind, Thread,
    Turned, Value,
};
use crate::{Held, Holder, HolderFault};
use crate::{Restate, Unit};

/// How far a frame's direction may be from square to its normal, as the
/// cosine of the angle between them.
const SQUARE_EPS: f64 = 1e-6;

/// How far apart an arc's two ends may be in their distance from the
/// centre written for it, in millimetres, whatever unit the file is
/// written in.
pub(crate) const ARC_WITHIN: f64 = 0.001;

/// An arc row's centre and whether it turns counter-clockwise: `arc`,
/// two numbers and `cw` or `ccw`. `None` for a row that does not begin
/// with `arc`, and `Some(None)` for one that does and says no arc.
fn arc_row(text: &str) -> Option<Option<([f64; 2], bool)>> {
    let mut words = text.split_whitespace();
    if words.next() != Some("arc") {
        return None;
    }
    let rest: Vec<&str> = words.collect();
    let said = match rest[..] {
        [u, v, way @ ("cw" | "ccw")] => {
            numbers::<2>(&format!("{u} {v}")).map(|c| (c, way == "ccw"))
        }
        _ => None,
    };
    Some(said)
}

/// The centre nearest the one written that is the same distance from
/// both ends of an arc: the one written, moved along the line between
/// the ends to stand midway of them.
fn midway(centre: [f64; 2], from: [f64; 2], to: [f64; 2]) -> [f64; 2] {
    let along = [to[0] - from[0], to[1] - from[1]];
    let len2 = along[0] * along[0] + along[1] * along[1];
    if len2 <= 0.0 {
        return centre;
    }
    let middle = [0.5 * (from[0] + to[0]), 0.5 * (from[1] + to[1])];
    let off = ((centre[0] - middle[0]) * along[0] + (centre[1] - middle[1]) * along[1]) / len2;
    [centre[0] - along[0] * off, centre[1] - along[1] * off]
}

/// The kinds of tool there are, as a fault names them.
const TOOL_KINDS: &str =
    "`Endmill`, `Ballmill`, `Drill`, `TSlotCutter`, `CornerRounder`, `ChamferMill`, `Tap`, `Reamer` and `BoringBar`";

/// The kinds of run there are, as a fault names them.
pub(crate) const RUN_KINDS: &str =
    "`Face`, `Pocket`, `Side`, `Edge`, `Drill`, `Spot`, `Tap`, `Ream` and `Bore`";

/// Everything read so far.
#[derive(Default)]
pub(crate) struct Reading {
    units: Option<Unit>,
    machine: Option<String>,
    stock: Option<Blank>,
    holders: Vec<Holder>,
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
pub(crate) fn quoted(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains('"')).then_some(inner)
}

/// A box or a cylinder as a bracket says it, its lengths written in a
/// unit `per` millimetres long: `w`, `l`, `h`, `x`, `y` and `z`, or for
/// one that is `round` `dia`, `h`, `base` and `axis`. `line` is the
/// statement's.
fn shape(body: &mut Body, line: usize, round: bool, per: f64) -> Result<Blank, ProjectError> {
    if round {
        let dia = body.need_number(line, "dia")? * per;
        let height = body.need_number(line, "h")? * per;
        let [x, y, z] = body.need_triple(line, "base")?.map(|v| v * per);
        let [i, j, k] = body.need_triple(line, "axis")?;
        let Some(axis) = V3::new(i, j, k).unit() else {
            return fail(line, Fault::Direction("axis"));
        };
        // The cylinder stands on the centre of its base and runs `h`
        // along its axis.
        Ok(Blank::Cylinder {
            base: P3::new(x, y, z),
            axis,
            radius: dia / 2.0,
            height,
        })
    } else {
        let mut size = |name| body.need_number(line, name).map(|v| v * per);
        let (w, l, h) = (size("w")?, size("l")?, size("h")?);
        let (x, y, z) = (size("x")?, size("y")?, size("z")?);
        // The box hangs from its top, which is at `z`.
        Ok(Blank::Box {
            min: P3::new(x, y, z - h),
            max: P3::new(x + w, y + l, z),
        })
    }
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
        const WAY: &str = "units mm or units inch";
        let Some(unit) = Unit::of(&s.rest).filter(|_| s.body.is_none()) else {
            return fail(s.line, Fault::Written(WAY));
        };
        if self.units.replace(unit).is_some() {
            return fail(s.line, Fault::Twice("units".to_string()));
        }
        Ok(())
    }

    /// How many millimetres one of the text's unit is. Every length and
    /// every feed the text gives is multiplied by it once, where it is
    /// read, and is millimetres from there on.
    fn per(&self) -> f64 {
        self.units.map_or(1.0, Unit::mm)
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
        const WAY: &str =
            "stock Box(w=, l=, h=, x=, y=, z=) or stock Cylinder(dia=, h=, base=x y z, axis=x y z)";
        let [kind] = words(s, WAY)?;
        if kind == "Profile" {
            return fail(s.line, Fault::NotRead(kind.to_string()));
        }
        if !matches!(kind, "Box" | "Cylinder") {
            return fail(
                s.line,
                Fault::Kind {
                    what: "stock",
                    name: kind.to_string(),
                    kinds: "`Box` and `Cylinder`",
                },
            );
        }
        let round = kind == "Cylinder";
        let mut body = bracket(s, WAY)?;
        let blank = shape(&mut body, s.line, round, self.per())?;
        body.done(false)?;
        if let Err(e) = blank.check() {
            return fail(s.line, Fault::Stock(e));
        }
        if self.stock.replace(blank).is_some() {
            return fail(s.line, Fault::Twice("stock".to_string()));
        }
        Ok(())
    }

    fn fixture(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        const WAY: &str = "fixture Name Box(setup=, w=, l=, h=, x=, y=, z=) or fixture Name Cylinder(setup=, dia=, h=, base=x y z, axis=x y z)";
        let [name, kind] = words(s, WAY)?;
        let all: Vec<&Fixture> = self.setups.iter().flat_map(|s| &s.fixtures).collect();
        fresh(s.line, name, &all, |f| &f.name)?;
        if !matches!(kind, "Box" | "Cylinder") {
            return fail(
                s.line,
                Fault::Kind {
                    what: "fixture",
                    name: kind.to_string(),
                    kinds: "`Box` and `Cylinder`",
                },
            );
        }
        let (name, round) = (name.to_string(), kind == "Cylinder");
        let mut body = bracket(s, WAY)?;
        let setup = named(&mut body, s.line, "setup", "setup", &self.setups, |t| {
            &t.name
        })?;
        let shape = shape(&mut body, s.line, round, self.per())?;
        body.done(false)?;
        if shape.check().is_err() {
            return fail(s.line, Fault::NoSolid(name));
        }
        self.setups[setup].fixtures.push(Fixture {
            name,
            line: s.line,
            shape,
        });
        Ok(())
    }

    fn tool(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        if let Some(name) = s.rest.split_whitespace().next() {
            fresh(s.line, name, &self.tools, |t| &t.name)?;
        }
        let mut tool = Self::named_tool(s, self.per())?;
        if let Some(held) = &tool.held {
            let found = self.holders.iter().find(|h| h.name == held.holder);
            let Some(holder) = found else {
                return fail(
                    held.line,
                    Fault::NoSuch {
                        what: "holder",
                        name: held.holder.clone(),
                    },
                );
            };
            if let Err(e) = holder.seat(&mut tool.tool, held) {
                return fail(s.line, Fault::Seat(e));
            }
            if let Err(e) = tool.tool.check() {
                return fail(s.line, Fault::Tool(e));
            }
        }
        self.tools.push(tool);
        Ok(())
    }

    /// Reads a tool statement, its lengths written in a unit `per`
    /// millimetres long. A project's tools and a library's are read by
    /// it alike.
    pub(crate) fn named_tool(s: &mut Statement, per: f64) -> Result<NamedTool, ProjectError> {
        const WAY: &str = "tool T1 Kind(dia=, ...)";
        let [name, kind] = words(s, WAY)?;
        let number = name
            .strip_prefix('T')
            .filter(|digits| !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
            .and_then(|digits| digits.parse::<u32>().ok());
        let Some(number) = number else {
            return fail(s.line, Fault::ToolName(name.to_string()));
        };
        let kind = match Kind::named(kind) {
            Some(Kind::FormTool) => return fail(s.line, Fault::NotRead(kind.to_string())),
            Some(kind) => kind,
            None => {
                return fail(
                    s.line,
                    Fault::Kind {
                        what: "tool",
                        name: kind.to_string(),
                        kinds: TOOL_KINDS,
                    },
                )
            }
        };
        let name = name.to_string();
        let mut body = bracket(s, WAY)?;
        if body.field_at("dia").is_none() {
            return body.missing(s.line, "dia");
        }
        let mut length = |name| body.number(name).map(|v| v.map(|v| v * per));
        let Some(dia) = length("dia")? else {
            return fail(s.line, Fault::Missing("dia"));
        };
        let mut tool = Tool::new(kind, dia);
        tool.flute_len = length("flute_len")?;
        tool.shank_dia = length("shank_dia")?;
        tool.neck_dia = length("neck_dia")?;
        tool.neck_len = length("neck_len")?;
        tool.stickout = length("stickout")?;
        tool.gauge_len = length("gauge_len")?;
        tool.overall_len = length("overall_len")?;
        tool.holder_nose_dia = length("holder_nose_dia")?;
        tool.holder_nose_len = length("holder_nose_len")?;
        tool.holder_body_dia = length("holder_body_dia")?;
        // An angle, whatever unit the lengths are in.
        tool.point = body.number("point")?;
        tool.pitch = body.number("pitch")?.map(|v| v * per);
        tool.hole_dia = body.number("hole_dia")?.map(|v| v * per);
        tool.corner_radius = body.number("corner_radius")?.map(|v| v * per);
        // What is ground into a tool that cuts with its form. An error
        // or a trail-off that is not stated is none.
        match kind {
            Kind::ChamferMill => {
                tool.chamfer = Some(Chamfer {
                    angle: body.need_number(s.line, "angle")?,
                    angle_error: body.number("angle_error")?.unwrap_or(0.0),
                    gauge_dia: body.need_number(s.line, "gauge_dia")? * per,
                    gauge_z: body.need_number(s.line, "gauge_z")? * per,
                    tip_dia: body.need_number(s.line, "tip_dia")? * per,
                    measured: false,
                });
            }
            Kind::CornerRounder => {
                tool.rounder = Some(Rounder {
                    radius: body.need_number(s.line, "radius")? * per,
                    effective_dia: body.need_number(s.line, "effective_dia")? * per,
                    gauge_z: body.need_number(s.line, "gauge_z")? * per,
                    pilot: body.need_number(s.line, "pilot")? * per,
                    radius_error: body.number("radius_error")?.unwrap_or(0.0) * per,
                    trail_wall: body.number("trail_wall")?.unwrap_or(0.0),
                    trail_face: body.number("trail_face")?.unwrap_or(0.0),
                    measured: false,
                });
            }
            _ => {}
        }
        // Between quotes it is a name for people. A bare word is a
        // holder the project declares, which the tool is seated in.
        let mut held = None;
        if let Some((line, text)) = body.take("holder") {
            let word = !text.is_empty() && !text.contains('"');
            match quoted(text) {
                Some(holder) => tool.holder = Some(holder.to_string()),
                None if word => {
                    held = Some(Held {
                        holder: text.to_string(),
                        line,
                        seated: None,
                    })
                }
                None => return fail(line, Fault::Value("holder")),
            }
        }
        if let Some((line, text)) = body.take("seated") {
            let seated = crate::text::number(text).filter(|v| v.is_finite() && *v > 0.0);
            match (held.as_mut(), seated) {
                (Some(held), Some(seated)) => held.seated = Some(seated * per),
                (None, _) => return fail(line, Fault::Seated),
                (_, None) => return fail(line, Fault::Value("seated")),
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
        Ok(NamedTool {
            name,
            id: ToolId(number),
            tool,
            held,
        })
    }

    fn holder(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        const WAY: &str =
            "holder Name(length=, bore_dia=, bore_depth=, grip=, takes=narrowest widest) with rows of how far back from the nose face and the diameter there";
        let [name] = words(s, WAY)?;
        fresh(s.line, name, &self.holders, |h| &h.name)?;
        let name = name.to_string();
        let per = self.per();
        let mut body = bracket(s, WAY)?;
        let mut long = |field| body.need_number(s.line, field).map(|v| v * per);
        let (length, bore_dia) = (long("length")?, long("bore_dia")?);
        let (bore_depth, grip) = (long("bore_depth")?, long("grip")?);
        let pair = |text: &str| {
            let found: Vec<Option<f64>> =
                text.split_whitespace().map(crate::text::number).collect();
            match found[..] {
                [Some(a), Some(b)] => Some((a * per, b * per)),
                _ => None,
            }
        };
        let (at, text) = body.need(s.line, "takes")?;
        let Some(takes) = pair(text) else {
            return fail(at, Fault::Value("takes"));
        };
        let mut outline = Vec::new();
        for row in &body.rows {
            match pair(&row.text) {
                Some(point) => outline.push(point),
                None => return fail(row.line, Fault::Holder(HolderFault::Row(row.text.clone()))),
            }
        }
        body.done(true)?;
        let holder = Holder {
            name,
            line: s.line,
            length,
            bore_dia,
            bore_depth,
            grip,
            takes,
            outline,
        };
        if let Err(e) = holder.check() {
            return fail(s.line, Fault::Holder(e));
        }
        self.holders.push(holder);
        Ok(())
    }

    fn setup(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        const WAY: &str =
            "setup Name(offset=, sits=x y z) or setup Name(offset=, sits=x y z, x=x y z, z=x y z)";
        let [name] = words(s, WAY)?;
        fresh(s.line, name, &self.setups, |t| &t.name)?;
        let name = name.to_string();
        let mut body = bracket(s, WAY)?;
        let (at, offset) = body.need(s.line, "offset")?;
        if offset.is_empty() || offset.contains(char::is_whitespace) {
            return fail(at, Fault::Value("offset"));
        }
        let offset = offset.to_string();
        let [x, y, z] = body.need_triple(s.line, "sits")?.map(|v| v * self.per());
        // Where the part's x and z point on the machine.
        let turned = if body.all_or_none(s.line, &TURNED)? {
            let direction = |[x, y, z]: [f64; 3]| V3::new(x, y, z).unit();
            let along_x = direction(body.need_triple(s.line, "x")?);
            let along_z = direction(body.need_triple(s.line, "z")?);
            let (Some(along_x), Some(along_z)) = (along_x, along_z) else {
                return fail(s.line, Fault::Turned);
            };
            if along_z.dot(along_x).abs() > SQUARE_EPS {
                return fail(s.line, Fault::Turned);
            }
            // What is left of x once it is square to z.
            let Some(along_x) = (along_x - along_z * along_z.dot(along_x)).unit() else {
                return fail(s.line, Fault::Turned);
            };
            Some(Turned {
                x: along_x,
                y: along_z.cross(along_x),
                z: along_z,
            })
        } else {
            None
        };
        // Where the setup's program says again everything in force: at
        // each run, unless the setup says another.
        let restate = match body.take("restate") {
            Some((at, said)) => match chosen(&RESTATES, said) {
                Some(restate) => restate,
                None => return fail(at, Fault::Value("restate")),
            },
            None => Restate::default(),
        };
        // A setup's program has a header unless the setup turns it off.
        let header = match body.take("header") {
            Some((at, said)) => match chosen(&HEADERS, said) {
                Some(header) => header,
                None => return fail(at, Fault::Value("header")),
            },
            None => true,
        };
        // What the setup's runs leave out.
        let (skips_air, trims_air) = match body.take("skip") {
            Some((at, said)) => match chosen(&SKIPS, said) {
                Some(skips) => (true, skips == Skips::Stretches),
                None => return fail(at, Fault::Value("skip")),
            },
            None => (false, false),
        };
        // How its tools come down to material and leave it. A feed for
        // the ways through air needs the height it ends at.
        let approach = {
            let mut positive = |name| match body.number(name)? {
                Some(v) if v <= 0.0 => {
                    fail(body.line_of(name).unwrap_or(s.line), Fault::Value(name))
                }
                v => Ok(v.map(|v| v * self.per())),
            };
            match (positive("feed_height")?, positive("fast_feed")?) {
                (Some(feed_height), fast_feed) => Some(Approach {
                    feed_height,
                    fast_feed,
                }),
                (None, None) => None,
                (None, Some(_)) => return body.missing(s.line, "feed_height"),
            }
        };
        body.done(false)?;
        self.setups.push(Setup {
            name,
            offset,
            sits: P3::new(x, y, z),
            turned,
            skips_air,
            trims_air,
            approach,
            restate,
            header,
            fixtures: Vec::new(),
        });
        Ok(())
    }

    fn frame(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        const WAY: &str = "frame Name(origin=x y z, normal=x y z, u=x y z)";
        let [name] = words(s, WAY)?;
        fresh(s.line, name, &self.frames, |t| &t.name)?;
        let name = name.to_string();
        let mut body = bracket(s, WAY)?;
        let [x, y, z] = body.need_triple(s.line, "origin")?.map(|v| v * self.per());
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
        const WAY: &str = "curve Name Loop(frame=, then a row `u v` for each corner, and after a corner `arc cu cv cw` or `arc cu cv ccw` for an arc from it to the next) or curve Name Circle(frame=, centre=u v, dia=), which may have thread=dia pitch";
        let [name, kind] = words(s, WAY)?;
        fresh(s.line, name, &self.curves, |t| &t.name)?;
        if kind == "Spline" {
            return fail(s.line, Fault::NotRead(kind.to_string()));
        }
        if !matches!(kind, "Loop" | "Circle") {
            return fail(
                s.line,
                Fault::Kind {
                    what: "curve",
                    name: kind.to_string(),
                    kinds: "`Loop` and `Circle`",
                },
            );
        }
        let (name, round) = (name.to_string(), kind == "Circle");
        let mut body = bracket(s, WAY)?;
        let frame = named(&mut body, s.line, "frame", "frame", &self.frames, |f| {
            &f.name
        })?;
        if round {
            let (at, text) = body.need(s.line, "centre")?;
            let Some(centre) = numbers::<2>(text) else {
                return fail(at, Fault::Value("centre"));
            };
            let centre = centre.map(|v| v * self.per());
            let dia = body.need_number(s.line, "dia")? * self.per();
            // A thread is wider than the hole it is cut in, and its
            // pitch is a length as its diameter is.
            let thread = match body.take("thread") {
                None => None,
                Some((at, text)) => match numbers::<2>(text).map(|t| t.map(|v| v * self.per())) {
                    Some([across, pitch]) if across > dia && pitch > 0.0 => {
                        Some(Thread { dia: across, pitch })
                    }
                    _ => return fail(at, Fault::Value("thread")),
                },
            };
            body.done(false)?;
            if dia <= 0.0 {
                return fail(s.line, Fault::Value("dia"));
            }
            // One corner, where the circle is farthest along the frame's
            // first direction, and an arc from it to itself.
            self.curves.push(Curve {
                name,
                frame,
                corners: vec![[centre[0] + 0.5 * dia, centre[1]]],
                edges: vec![Edge::Arc { centre, ccw: true }],
                thread,
            });
            return Ok(());
        }
        body.done(true)?;
        let mut corners: Vec<[f64; 2]> = Vec::with_capacity(body.rows.len());
        let mut edges: Vec<Edge> = Vec::with_capacity(body.rows.len());
        // The line each arc is written on, by the corner it leaves.
        let mut arcs: Vec<(usize, usize)> = Vec::new();
        for row in &body.rows {
            match arc_row(&row.text) {
                None => match numbers::<2>(&row.text) {
                    Some(corner) => {
                        corners.push(corner.map(|v| v * self.per()));
                        edges.push(Edge::Line);
                    }
                    None => return fail(row.line, Fault::Row(row.text.clone())),
                },
                Some(None) => return fail(row.line, Fault::Row(row.text.clone())),
                Some(Some((centre, ccw))) => match edges.last_mut() {
                    Some(edge @ Edge::Line) => {
                        let centre = centre.map(|v| v * self.per());
                        *edge = Edge::Arc { centre, ccw };
                        arcs.push((edges.len() - 1, row.line));
                    }
                    _ => return fail(row.line, Fault::ArcFrom(row.text.clone())),
                },
            }
        }
        for (at, line) in arcs {
            let (from, to) = (corners[at], corners[(at + 1) % corners.len()]);
            let Edge::Arc { centre, ccw } = edges[at] else {
                continue;
            };
            let far = |p: [f64; 2]| (p[0] - centre[0]).phypot(p[1] - centre[1]);
            let (above, below) = (far(from), far(to));
            if !((above - below).abs() <= ARC_WITHIN && above > 0.0 && below > 0.0) {
                // Said in the unit the file is written in.
                let per = self.per();
                return fail(
                    line,
                    Fault::ArcEnds {
                        above: above / per,
                        below: below / per,
                        within: ARC_WITHIN / per,
                    },
                );
            }
            edges[at] = Edge::Arc {
                centre: midway(centre, from, to),
                ccw,
            };
        }
        self.curves.push(Curve {
            name,
            frame,
            corners,
            edges,
            thread: None,
        });
        Ok(())
    }

    fn surface(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        const WAY: &str =
            "surface Name Region(loop=, less=), surface Name Extrude(loop=, low=, high=, side=), which may have less=, within=, point=, chamfer= or round=, or surface Name Ruled(low=, high=, side=)";
        let [name, kind] = words(s, WAY)?;
        fresh(s.line, name, &self.surfaces, |t| &t.name)?;
        if matches!(kind, "Revolve" | "Patch" | "Face") {
            return fail(s.line, Fault::NotRead(kind.to_string()));
        }
        if !matches!(kind, "Region" | "Extrude" | "Ruled") {
            return fail(
                s.line,
                Fault::Kind {
                    what: "surface",
                    name: kind.to_string(),
                    kinds: "`Region`, `Extrude` and `Ruled`",
                },
            );
        }
        if kind == "Ruled" {
            return self.ruled(name.to_string(), s, WAY);
        }
        let walls = kind == "Extrude";
        let name = name.to_string();
        let line = s.line;
        let mut body = bracket(s, WAY)?;
        let curve = named(&mut body, line, "loop", "curve", &self.curves, |l| &l.name)?;
        let drawn = &self.curves[curve];
        let frame = &self.frames[drawn.frame];
        let (origin, u, v) = (frame.origin, frame.u, frame.v());
        let (kind, point, less, within) = if walls {
            let low = body.need_number(line, "low")? * self.per();
            let high = body.need_number(line, "high")? * self.per();
            let (at, said) = body.need(line, "side")?;
            let Some(side) = chosen(&SIDES, said) else {
                return fail(at, Fault::Value("side"));
            };
            // Fields that have no place beside each other.
            for (one, other, fault) in APART {
                if let (Some(_), Some(at)) = (body.field_at(one), body.line_of(other)) {
                    return fail(at, fault);
                }
            }
            // The cone a drill's point leaves under a hole.
            let point = match body.take("point") {
                None => None,
                Some((at, text)) => {
                    let Some(angle) = number(text).filter(|a| *a > 0.0 && *a < 180.0) else {
                        return fail(at, Fault::Value("point"));
                    };
                    match drawn.circle() {
                        Some((centre, dia)) if may_point(Some(side), Some(true)) => Some(Pointed {
                            angle,
                            centre,
                            radius: dia / 2.0,
                        }),
                        _ => return fail(at, Fault::Pointed),
                    }
                }
            };
            // How the edge at the high end is broken: one way, or not.
            let chamfer = body.number("chamfer")?.map(|v| v * self.per());
            // Walls with both are refused above.
            let broken = match (chamfer, body.take("round")) {
                (Some(width), _) => Some(Break::Chamfer(width)),
                (None, Some((at, text))) => match number(text) {
                    Some(radius) => Some(Break::Round(radius * self.per())),
                    None => return fail(at, Fault::Value("round")),
                },
                (None, None) => None,
            };
            // The round where the walls meet what lies at their low end.
            let foot = body.number("foot_round")?.map(|v| v * self.per());
            // The loops that bound the space on the tool's side: those
            // left out of it, and the one the walls stand inside, each
            // with the line that names it.
            let bounds = |at: usize, wanted: &str| {
                let Some(found) = self.curves.iter().position(|c| c.name == wanted) else {
                    return fail(
                        at,
                        Fault::NoSuch {
                            what: "curve",
                            name: wanted.to_string(),
                        },
                    );
                };
                if self.curves[found].frame != drawn.frame {
                    let name = wanted.to_string();
                    let why = Bounded::OtherFrame;
                    return fail(at, Fault::Bound { name, why });
                }
                Ok(found)
            };
            let mut less: Vec<usize> = Vec::new();
            let mut less_at = line;
            if let Some((at, names)) = body.take("less") {
                less_at = at;
                if names.is_empty() {
                    return fail(at, Fault::Value("less"));
                }
                for wanted in names.split_whitespace() {
                    let found = bounds(at, wanted)?;
                    if less.contains(&found) {
                        return fail(at, Fault::Twice(wanted.to_string()));
                    }
                    less.push(found);
                }
            }
            let mut within_at = line;
            let has_within = within(side, !less.is_empty());
            let within = match body.take("within") {
                None => None,
                Some((at, _)) if has_within == Some(false) => return fail(at, Fault::WithinInside),
                Some((at, wanted)) => {
                    within_at = at;
                    Some(bounds(at, wanted)?)
                }
            };
            if within.is_none() && has_within == Some(true) {
                return fail(less_at, Fault::LessUnbounded);
            }
            body.done(false)?;
            let made = drawn
                .outline()
                .map_err(Into::into)
                .and_then(|outline| Extrude::of(origin, u, v, outline, low, high, side))
                .and_then(|walls| match broken {
                    Some(how) => walls.with_break(how),
                    None => Ok(walls),
                })
                .and_then(|walls| match foot {
                    Some(radius) => walls.with_foot(radius),
                    None => Ok(walls),
                });
            let walls = match made {
                Ok(walls) => walls,
                Err(e) => return fail(line, Fault::Extrude(e)),
            };
            let name_of = |c: usize| self.curves[c].name.clone();
            // A curve that is no outline bounds nothing.
            let outline_of = |at: usize, c: usize| match self.curves[c].outline() {
                Ok(outline) => Ok(outline),
                Err(e) => {
                    let why = match ExtrudeError::from(e) {
                        ExtrudeError::Point(i) => BoundError::Point(i),
                        ExtrudeError::Arc(i) => BoundError::Arc(i),
                        _ => BoundError::TooFewPoints,
                    };
                    let (name, why) = (name_of(c), Bounded::Loop(why));
                    fail(at, Fault::Bound { name, why })
                }
            };
            let standing = less
                .iter()
                .map(|&c| outline_of(less_at, c))
                .collect::<Result<Vec<_>, _>>()?;
            let holds = match within {
                Some(c) => Some(outline_of(within_at, c)?),
                None => None,
            };
            // Why one of them cannot bound the space, by its name.
            let said = |c: usize, why: BoundError| {
                let why = match why {
                    BoundError::Crosses => Bounded::Crosses,
                    BoundError::Apart if Some(c) == within => Bounded::Holds,
                    BoundError::Apart => Bounded::Apart,
                    BoundError::Leaves => Bounded::Leaves(within.map(name_of).unwrap_or_default()),
                    BoundError::Meets(other) => Bounded::Meets(name_of(less[other])),
                    BoundError::TooFewPoints
                    | BoundError::Point(_)
                    | BoundError::Arc(_)
                    | BoundError::NoArea => Bounded::Loop(why),
                };
                Fault::Bound {
                    name: name_of(c),
                    why,
                }
            };
            let walls = match (walls.bounded(holds, standing), within) {
                (Ok(walls), _) => walls,
                (Err(ExtrudeError::Less(i, why)), _) => return fail(less_at, said(less[i], why)),
                (Err(ExtrudeError::Within(why)), Some(c)) => return fail(within_at, said(c, why)),
                (Err(e), _) => return fail(line, Fault::Extrude(e)),
            };
            (SurfaceKind::Extrude(walls), point, less, within)
        } else {
            // The curves left out of the region, and the line that names
            // them.
            let mut less: Vec<usize> = Vec::new();
            let mut less_at = line;
            if let Some((at, names)) = body.take("less") {
                less_at = at;
                if names.is_empty() {
                    return fail(at, Fault::Value("less"));
                }
                for wanted in names.split_whitespace() {
                    let Some(found) = self.curves.iter().position(|c| c.name == wanted) else {
                        return fail(
                            at,
                            Fault::NoSuch {
                                what: "curve",
                                name: wanted.to_string(),
                            },
                        );
                    };
                    if less.contains(&found) {
                        return fail(at, Fault::Twice(wanted.to_string()));
                    }
                    if self.curves[found].frame != drawn.frame {
                        let name = wanted.to_string();
                        let why = Islanded::OtherFrame;
                        return fail(at, Fault::Island { name, why });
                    }
                    less.push(found);
                }
            }
            body.done(false)?;
            let made = drawn
                .outline()
                .map_err(Into::into)
                .and_then(|outline| Region::of(origin, u, v, outline));
            let region = match made {
                Ok(region) => region,
                Err(e) => return fail(line, Fault::Region(e)),
            };
            let named = |c: usize| self.curves[less[c]].name.clone();
            let mut islands = Vec::with_capacity(less.len());
            for (at, &c) in less.iter().enumerate() {
                match self.curves[c].outline() {
                    Ok(island) => islands.push(island),
                    Err(e) => {
                        let (name, why) = (named(at), Islanded::Loop(e.into()));
                        return fail(less_at, Fault::Island { name, why });
                    }
                }
            }
            let region = match region.without(islands) {
                Ok(region) => region,
                Err(RegionError::Island(island, e)) => {
                    let why = match e {
                        IslandError::Outside => Islanded::Outside,
                        IslandError::Crosses => Islanded::Crosses,
                        IslandError::Meets(other) => Islanded::Meets(named(other)),
                        IslandError::TooFewPoints => Islanded::Loop(RegionError::TooFewPoints),
                        IslandError::Point(i) => Islanded::Loop(RegionError::Point(i)),
                        IslandError::Arc(i) => Islanded::Loop(RegionError::Arc(i)),
                        IslandError::NoArea => Islanded::Loop(RegionError::NoArea),
                    };
                    let name = named(island);
                    return fail(less_at, Fault::Island { name, why });
                }
                Err(e) => return fail(line, Fault::Region(e)),
            };
            self.surfaces.push(Surface {
                name,
                curve,
                less,
                within: None,
                high: None,
                point: None,
                kind: SurfaceKind::Region(region),
            });
            return Ok(());
        };
        self.surfaces.push(Surface {
            name,
            curve,
            less,
            within,
            high: None,
            point,
            kind,
        });
        Ok(())
    }

    /// Walls ruled between a low loop and a high loop.
    fn ruled(
        &mut self,
        name: String,
        s: &mut Statement,
        way: &'static str,
    ) -> Result<(), ProjectError> {
        let line = s.line;
        let mut body = bracket(s, way)?;
        let low = named(&mut body, line, "low", "curve", &self.curves, |l| &l.name)?;
        let high = named(&mut body, line, "high", "curve", &self.curves, |l| &l.name)?;
        let (at, said) = body.need(line, "side")?;
        let Some(side) = chosen(&SIDES, said) else {
            return fail(at, Fault::Value("side"));
        };
        body.done(false)?;
        let drawing = |c: usize| {
            let curve = &self.curves[c];
            let frame = &self.frames[curve.frame];
            curve.outline().map(|outline| Drawing {
                origin: frame.origin,
                u: frame.u,
                v: frame.v(),
                outline,
            })
        };
        let made = match (drawing(low), drawing(high)) {
            (Ok(low), Ok(high)) => Ruled::of(low, high, side),
            (Err(e), _) => Err(RuledError::Low(e.into())),
            (_, Err(e)) => Err(RuledError::High(e.into())),
        };
        let walls = match made {
            Ok(walls) => walls,
            Err(e) => return fail(line, Fault::Ruled(e)),
        };
        self.surfaces.push(Surface {
            name,
            curve: low,
            less: Vec::new(),
            within: None,
            high: Some(high),
            point: None,
            kind: SurfaceKind::Ruled(walls),
        });
        Ok(())
    }

    fn run(&mut self, s: &mut Statement) -> Result<(), ProjectError> {
        const WAY: &str =
            "run Face(...), run Pocket(...), run Side(...), run Edge(...), run Drill(...), run Spot(...), run Tap(...), run Ream(...) or run Bore(...)";
        let kind = match words(s, WAY)? {
            ["Drill"] => return self.down_holes(s, WAY, "Drill"),
            ["Spot"] => return self.down_holes(s, WAY, "Spot"),
            ["Tap"] => return self.down_holes(s, WAY, "Tap"),
            ["Ream"] => return self.down_holes(s, WAY, "Ream"),
            ["Bore"] => return self.down_holes(s, WAY, "Bore"),
            ["Face"] => "Face",
            ["Pocket"] => "Pocket",
            ["Side"] => "Side",
            ["Edge"] => "Edge",
            [other] => {
                return fail(
                    s.line,
                    Fault::Kind {
                        what: "run",
                        name: other.to_string(),
                        kinds: RUN_KINDS,
                    },
                )
            }
        };
        let line = s.line;
        let per = self.per();
        // A length or a feed, in millimetres.
        let scaled = |v: Option<f64>| v.map(|v| v * per);
        let mut body = bracket(s, WAY)?;
        let setup = named(&mut body, line, "setup", "setup", &self.setups, |t| &t.name)?;
        let tool = named(&mut body, line, "tool", "tool", &self.tools, |t| &t.name)?;
        // The field that names the surface, and the line it is on.
        let field = match kind {
            "Face" => "on",
            "Pocket" => "floor",
            _ => "walls",
        };
        let named_at = body.need(line, field)?.0;
        let surface = named(&mut body, line, field, "surface", &self.surfaces, |t| {
            &t.name
        })?;
        // Walls that lean are no floor's walls, and what is cut of them
        // is no floor and no walls a floor ends at.
        let ruled = matches!(self.surfaces[surface].kind, SurfaceKind::Ruled(_));
        let direction = |body: &mut Body| {
            let (at, said) = body.need(line, "direction")?;
            match chosen(&DIRECTIONS, said) {
                Some(direction) => Ok(direction),
                None => fail(at, Fault::Value("direction")),
            }
        };
        // How the tool comes down into material, with the fields that
        // way of coming down has and no others. A run that need not say
        // and does not comes straight down, and is read as saying
        // nothing.
        let entry = |body: &mut Body, needed: bool| {
            let said = match needed {
                true => Some(body.need(line, "entry")?),
                false => body.take("entry"),
            };
            let says = said.is_some();
            let (at, said) = said.unwrap_or((line, ENTRIES[0].0));
            let Some((word, has)) = ENTRIES.into_iter().find(|(word, _)| *word == said) else {
                return fail(at, Fault::Value("entry"));
            };
            let mut stated = |field: &'static str, has: bool| {
                if has {
                    return body.need_number(at, field).map(Some);
                }
                match body.take(field) {
                    Some((at, _)) => fail(at, Fault::NotWith { field, entry: word }),
                    None => Ok(None),
                }
            };
            let angle = stated("ramp", has.contains(&"ramp"))?;
            let diameter = scaled(stated("helix", has.contains(&"helix"))?);
            let entry = match (angle, diameter) {
                (Some(angle), Some(diameter)) => Entry::Helix { angle, diameter },
                (Some(angle), None) => Entry::Ramp { angle },
                _ => Entry::Plunge,
            };
            Ok(says.then_some(entry))
        };
        let cut = match kind {
            "Face" => Cut::Face {
                on: surface,
                stepover: body.need_number(line, "stepover")? * per,
            },
            "Pocket" => Cut::Pocket {
                floor: surface,
                stepover: body.need_number(line, "stepover")? * per,
                direction: direction(&mut body)?,
                chord: scaled(body.number("chord")?),
                entry: entry(&mut body, true)?.unwrap_or(Entry::Plunge),
                leave_wall: scaled(body.number("leave_wall")?),
            },
            "Edge" => Cut::Edge {
                walls: surface,
                direction: direction(&mut body)?,
                chord: scaled(body.number("chord")?),
                lead: scaled(body.number("lead")?),
            },
            _ => Cut::Side {
                walls: surface,
                direction: direction(&mut body)?,
                chord: scaled(body.number("chord")?),
                lead: scaled(body.number("lead")?),
                stepover: scaled(body.number("stepover")?),
                width: scaled(body.number("width")?),
                spring: match body.take("spring") {
                    None => None,
                    Some((at, text)) => match text.parse::<usize>() {
                        Ok(count) => Some(count),
                        Err(_) => return fail(at, Fault::Value("spring")),
                    },
                },
                entry: entry(&mut body, false)?,
                // Ruled walls stand on no floor: the field is not read
                // for them, and so is refused by its name.
                leave_floor: match ruled {
                    true => None,
                    false => scaled(body.number("leave_floor")?),
                },
                wear: match body.take("wear") {
                    None => false,
                    Some((at, said)) => match chosen(&WEARS, said) {
                        Some(wear) => wear,
                        None => return fail(at, Fault::Value("wear")),
                    },
                },
            },
        };
        // Wear compensation comes on and goes off during a lead.
        if let Cut::Side {
            wear: true,
            lead: None,
            ..
        } = cut
        {
            return fail(line, Fault::Missing("lead"));
        }
        // An edge is broken in one pass at one height: it has no
        // stepdown and leaves no stock, and neither is read for it.
        let levelled = !matches!(cut, Cut::Edge { .. });
        // The stock a run leaves on what it is pointed at is said by
        // what that is: a floor, walls a floor ends at, or neither.
        let leave = match cut {
            Cut::Face { .. } | Cut::Pocket { .. } => "leave_floor",
            Cut::Side { .. } if !ruled => "leave_wall",
            _ => "leave",
        };
        let how = Pass {
            feed: body.need_number(line, "feed")? * per,
            plunge: body.need_number(line, "plunge")? * per,
            lift: body.need_number(line, "lift")? * per,
            stepdown: if levelled {
                body.need_number(line, "stepdown")? * per
            } else {
                f64::INFINITY
            },
            leave: if levelled {
                scaled(body.number(leave)?)
            } else {
                None
            },
        };
        let spindle = body.need_number(line, "spindle")?;
        let (at, said) = body.need(line, "coolant")?;
        let Some(coolant) = chosen(&COOLANTS, said) else {
            return fail(at, Fault::Value("coolant"));
        };
        body.done(false)?;
        let cuts = &self.surfaces[surface];
        if !cut.cuts().contains(&cuts.kind.word()) {
            return fail(named_at, Fault::WrongKind(wrong_kind(&cut, cuts)));
        }
        if let (Cut::Edge { .. }, SurfaceKind::Extrude(walls)) = (&cut, &cuts.kind) {
            if walls.broken().is_none() {
                return fail(named_at, Fault::NoBreak(cuts.name.clone()));
            }
        }
        // A run whose path holds an arc states its chord, and one whose
        // path holds none states no chord.
        let (chord, helix) = match &cut {
            Cut::Pocket { chord, entry, .. } => {
                (Some(*chord), matches!(entry, Entry::Helix { .. }))
            }
            Cut::Side { chord, entry, .. } => {
                (Some(*chord), matches!(entry, Some(Entry::Helix { .. })))
            }
            Cut::Edge { chord, .. } => (Some(*chord), false),
            _ => (None, false),
        };
        match chord.zip(has_arc(kind, &cuts.kind, helix)) {
            Some((None, true)) => return fail(line, Fault::Missing("chord")),
            Some((Some(_), false)) => {
                let at = body.take("chord").map_or(line, |(at, _)| at);
                return fail(at, Fault::NoCorner);
            }
            _ => {}
        }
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

impl Reading {
    /// Has every surface keep the rounds at the foot of the walls that
    /// stand on it. Refuses a surface that would take one away, on the
    /// line it is declared on.
    fn feet(&mut self, placed: &[Placed]) -> Result<(), ProjectError> {
        for at in 0..self.surfaces.len() {
            let Some(walls) = self.surfaces[at].extrude().filter(|w| w.foot() > 0.0) else {
                continue;
            };
            let walls = walls.clone();
            for other in (0..self.surfaces.len()).filter(|&other| other != at) {
                let told = match &mut self.surfaces[other].kind {
                    SurfaceKind::Region(region) => region.keep_foot(&walls),
                    SurfaceKind::Extrude(beside) => beside.keep_foot(&walls),
                    // Ruled walls stand on no plane a round at the foot
                    // of other walls is on.
                    SurfaceKind::Ruled(_) => Ok(()),
                };
                if let Err(why) = told {
                    let mut lines = placed.iter().filter(|p| p.line == Line::Surface);
                    let line = lines.nth(other).map_or(1, |p| p.first);
                    let walls = self.surfaces[at].name.clone();
                    let surface = self.surfaces[other].name.clone();
                    return fail(
                        line,
                        Fault::Foot {
                            walls,
                            surface,
                            why,
                        },
                    );
                }
            }
        }
        Ok(())
    }

    /// A run that goes down holes, of the kind this word says: the
    /// circles it names, in their order, and how it goes down them.
    fn down_holes(
        &mut self,
        s: &mut Statement,
        way: &'static str,
        kind: &'static str,
    ) -> Result<(), ProjectError> {
        let line = s.line;
        let per = self.per();
        let mut body = bracket(s, way)?;
        let setup = named(&mut body, line, "setup", "setup", &self.setups, |t| &t.name)?;
        let tool_at = body.need(line, "tool")?.0;
        let tool = named(&mut body, line, "tool", "tool", &self.tools, |t| &t.name)?;
        let with = &self.tools[tool];
        let takes = Cut::tools(kind).unwrap_or_default();
        if !takes.contains(&with.tool.kind) {
            let (tool, is) = (with.name.clone(), with.tool.kind.name());
            return fail(
                tool_at,
                match kind {
                    "Drill" => Fault::NotDrill { tool, kind: is },
                    "Spot" => Fault::NotTool {
                        run: kind,
                        takes: "a `Drill` or a `ChamferMill`",
                        tool,
                        kind: with.tool.kind,
                    },
                    "Tap" => Fault::NotTool {
                        run: kind,
                        takes: "a `Tap`",
                        tool,
                        kind: with.tool.kind,
                    },
                    "Ream" => Fault::NotTool {
                        run: kind,
                        takes: "a `Reamer`",
                        tool,
                        kind: with.tool.kind,
                    },
                    _ => Fault::NotTool {
                        run: kind,
                        takes: "a `BoringBar`",
                        tool,
                        kind: with.tool.kind,
                    },
                },
            );
        }
        let pitch = with.tool.pitch;
        let (at, names) = body.need(line, "holes")?;
        if names.is_empty() {
            return fail(at, Fault::Value("holes"));
        }
        let mut holes: Vec<usize> = Vec::new();
        for wanted in names.split_whitespace() {
            let Some(found) = self.curves.iter().position(|c| c.name == wanted) else {
                let (what, name) = ("curve", wanted.to_string());
                return fail(at, Fault::NoSuch { what, name });
            };
            if holes.contains(&found) {
                return fail(at, Fault::Twice(wanted.to_string()));
            }
            if self.curves[found].circle().is_none() {
                return fail(at, Fault::NotCircle(wanted.to_string()));
            }
            holes.push(found);
        }
        // A length or a feed, in millimetres.
        let scaled = |v: Option<f64>| v.map(|v| v * per);
        let cut = match kind {
            "Drill" => {
                let depth = body.need_number(line, "depth")? * per;
                let peck = if body.all_or_none(line, &PECKED)? {
                    Some(Peck {
                        takes: body.need_number(line, "peck")? * per,
                        back: body.need_number(line, "back")? * per,
                    })
                } else {
                    None
                };
                Cut::Drill { holes, depth, peck }
            }
            "Spot" => {
                // How deep is said once: the depth, or in its place
                // the mouth or the chamfer.
                let mut said = Vec::new();
                for (field, to) in SPOT_DEEP.into_iter().zip([
                    SpotTo::Depth as fn(f64) -> SpotTo,
                    SpotTo::Mouth,
                    SpotTo::Chamfer,
                ]) {
                    let at = body.line_of(field).unwrap_or(line);
                    if let Some(length) = scaled(body.number(field)?) {
                        said.push((field, at, to(length)));
                    }
                }
                let to = match said[..] {
                    [] => return body.missing(line, "depth"),
                    [(_, _, to)] => to,
                    [(one, _, _), (other, at, _), ..] => {
                        return fail(at, Fault::SpotTwice { one, other })
                    }
                };
                let dwell = body.number("dwell")?;
                Cut::Spot { holes, to, dwell }
            }
            "Tap" => Cut::Tap {
                holes,
                depth: body.need_number(line, "depth")? * per,
            },
            _ => {
                let depth = body.need_number(line, "depth")? * per;
                let out = scaled(body.number("out")?);
                // A time, whatever unit the lengths are in.
                let dwell = body.number("dwell")?;
                match kind {
                    "Ream" => Cut::Ream {
                        holes,
                        depth,
                        out,
                        dwell,
                    },
                    _ => Cut::Bore {
                        holes,
                        depth,
                        out,
                        dwell,
                    },
                }
            }
        };
        // A tap states no feed: it goes its pitch for each turn.
        let stated = match kind {
            "Tap" => None,
            _ => Some(body.need_number(line, "feed")? * per),
        };
        let lift = body.need_number(line, "lift")? * per;
        let spindle = body.need_number(line, "spindle")?;
        let feed = stated.unwrap_or_else(|| tap_feed(pitch.unwrap_or(0.0), spindle));
        let (at, said) = body.need(line, "coolant")?;
        let Some(coolant) = chosen(&COOLANTS, said) else {
            return fail(at, Fault::Value("coolant"));
        };
        body.done(false)?;
        self.runs.push(Run {
            line,
            setup,
            tool,
            cut,
            how: Pass {
                feed,
                // A tool that goes down a hole has no feed coming down
                // but its feed, and takes no levels.
                plunge: 0.0,
                lift,
                stepdown: 0.0,
                leave: None,
            },
            spindle,
            coolant,
        });
        Ok(())
    }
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
        Line::Setup | Line::Frame | Line::Holder => (words.next(), None, false),
        Line::Tool | Line::Fixture | Line::Curve | Line::Surface => {
            (words.next(), words.next(), false)
        }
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

/// The version of a project's text this build writes, and the newest it
/// reads. A text that says none is of the first.
pub(crate) const VERSION: u32 = 1;

/// The old words of a project's text. A run once said the stock it
/// leaves as `leave` whatever it cut: a `Face` on its plane, which is
/// `leave_floor`; a `Pocket` on its floor and its walls alike, which is
/// `leave_floor` and `leave_wall` both; and a `Side` on its walls, which
/// is `leave_wall` where they are an `Extrude`. Round ruled walls
/// `leave` is the word still.
///
/// With them, under test alone, old words made up for the tests, which
/// no project was ever written with: a line word, a kind word, a field
/// of every kind of its line and a field of one kind.
pub(crate) const OLD: &[Old] = &[
    Old {
        was: "leave",
        now: "leave_floor",
        of: Of::Field {
            line: "run",
            kind: Some("Face"),
        },
    },
    Old {
        was: "leave",
        now: "leave_floor",
        of: Of::Field {
            line: "run",
            kind: Some("Pocket"),
        },
    },
    Old {
        was: "leave",
        now: "leave_wall",
        of: Of::Field {
            line: "run",
            kind: Some("Pocket"),
        },
    },
    Old {
        was: "leave",
        now: "leave_wall",
        of: Of::FieldWhere {
            line: "run",
            kind: "Side",
            names: "walls",
            declared: "surface",
            is: "Extrude",
        },
    },
    #[cfg(test)]
    Old {
        was: "was_tool",
        now: "tool",
        of: Of::Line,
    },
    #[cfg(test)]
    Old {
        was: "WasEndmill",
        now: "Endmill",
        of: Of::Kind { line: "tool" },
    },
    #[cfg(test)]
    Old {
        was: "was_dia",
        now: "dia",
        of: Of::Field {
            line: "tool",
            kind: None,
        },
    },
    #[cfg(test)]
    Old {
        was: "was_feed",
        now: "feed",
        of: Of::Field {
            line: "run",
            kind: Some("Face"),
        },
    },
];

/// Cuts a project's text into its statements, without its `version`
/// line, each old word read as the word that took its place, and says
/// where the old words stand.
fn cut(text: &str) -> Result<(Vec<Statement>, Swaps), ProjectError> {
    let mut found = versioned(text, VERSION)?;
    let mut swaps = Swaps::new();
    for s in &mut found {
        s.new_line(OLD, None, &mut swaps);
        let line = s.word.clone();
        s.new_words(OLD, &line, &mut swaps)?;
    }
    // A word that is old only beside what the statement names is read
    // once every statement's own words are the new ones.
    let declared: Vec<Declared> = found.iter().filter_map(Statement::declares).collect();
    for s in &mut found {
        s.new_words_where(OLD, &declared, &mut swaps)?;
    }
    Ok((found, swaps))
}

/// A project's text with every old word written as the word that took
/// its place, and every other byte as it was. A text that cannot be cut
/// is given back as it is.
pub(crate) fn modern(text: &str) -> std::borrow::Cow<'_, str> {
    match cut(text) {
        Ok((_, swaps)) if !swaps.is_empty() => swapped(text, swaps).into(),
        _ => text.into(),
    }
}

/// Cuts a project's text into its statements, each with its kind and
/// where it stands, in the order they are written.
pub(crate) fn placed(text: &str) -> Result<Vec<(Statement, Placed)>, ProjectError> {
    let mut found = Vec::new();
    // How many statements of each kind there are so far.
    let mut counts = [0usize; Line::Run as usize + 1];
    for s in cut(text)?.0 {
        let Some(kind) = Line::of(&s.word) else {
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
            Line::Holder => reading.holder(&mut s)?,
            Line::Tool => reading.tool(&mut s)?,
            Line::Setup => reading.setup(&mut s)?,
            Line::Fixture => reading.fixture(&mut s)?,
            Line::Frame => reading.frame(&mut s)?,
            Line::Curve => reading.curve(&mut s)?,
            Line::Surface => reading.surface(&mut s)?,
            Line::Run => reading.run(&mut s)?,
        }
    }
    reading.feet(&placed)?;
    let end = text.lines().count().max(1);
    let Some(units) = reading.units else {
        return fail(end, Fault::Lacks("units"));
    };
    let Some(stock) = reading.stock else {
        return fail(end, Fault::Lacks("stock"));
    };
    Ok(Project {
        file: None,
        fingerprint: crate::header::fingerprint(text),
        units,
        machine: reading.machine,
        rapid: None,
        stock,
        holders: reading.holders,
        tools: reading.tools,
        setups: reading.setups,
        frames: reading.frames,
        curves: reading.curves,
        surfaces: reading.surfaces,
        runs: reading.runs,
        comments: {
            let lines: Vec<&str> = text.lines().collect();
            placed.iter().map(|p| comment(&lines, p.first)).collect()
        },
        statements: placed,
    })
}

/// The comment written just above the statement that begins on this
/// line, from one, of a text cut into these lines: the lines right above
/// it that hold a comment and nothing else, from the highest, each
/// without its `#` and the spaces round what it says.
fn comment(lines: &[&str], first: usize) -> Vec<String> {
    let above = &lines[..first.saturating_sub(1).min(lines.len())];
    let mut said: Vec<String> = above
        .iter()
        .enumerate()
        .rev()
        .map(|(n, line)| match n {
            0 => line.strip_prefix('\u{feff}').unwrap_or(line),
            _ => line,
        })
        .map_while(|line| line.trim_start().strip_prefix('#'))
        .map(|line| line.trim().to_string())
        .collect();
    said.reverse();
    said
}
