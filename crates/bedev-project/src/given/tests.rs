use super::*;
use crate::read::placed;
use crate::{set_fields, EditError, Fault, TAKES};
use bedev_tool::ToolError;

/// A project with walls and floors of each shape a run's chord follows
/// from, and something of everything else a statement below names.
const BASE: &str = "\
units mm
stock Box(w=60, l=60, h=20, x=0, y=0, z=-20)
tool T1 Endmill(dia=6)
tool T2 TSlotCutter(dia=20, flute_len=3, neck_dia=8, neck_len=20)
tool T3 Drill(dia=5, point=118, flute_len=30)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Square Loop(frame=Deck, 10 10, 50 10, 50 50, 10 50)
curve Notch Loop(frame=Deck, 10 10, 50 10, 50 30, 30 30, 30 50, 10 50)
curve Hole Circle(frame=Deck, centre=30 30, dia=5)
curve Rim Circle(frame=Deck, centre=30 30, dia=58)
curve Post Circle(frame=Deck, centre=30 55, dia=2)
surface Flat Region(loop=Square)
surface Bent Region(loop=Notch)
surface Pit Extrude(loop=Square, low=-5, high=0, side=inside)
surface Boss Extrude(loop=Square, low=-5, high=0, side=outside)
frame Lid(origin=0 0 5, normal=0 0 1, u=1 0 0)
curve Wide Loop(frame=Lid, 9 9, 51 9, 51 51, 9 51)
surface Lean Ruled(low=Square, high=Wide, side=inside)
";

/// What reads after the base and the pass it is cut with.
const PASS: &str = "feed=500, plunge=200, lift=5, spindle=8000, coolant=on";

fn pocket(floor: &str, entry: &str, extra: &str) -> String {
    format!(
        "run Pocket(setup=Top, tool=T1, floor={floor}, stepover=2, stepdown=2, \
         direction=climb, entry={entry}{extra}, {PASS})"
    )
}

fn side(tool: &str, walls: &str, extra: &str) -> String {
    format!(
        "run Side(setup=Top, tool={tool}, walls={walls}, stepdown=2, direction=climb{extra}, \
         {PASS})"
    )
}

fn drill(extra: &str) -> String {
    format!(
        "run Drill(setup=Top, tool=T3, holes=Hole, depth=5{extra}, feed=100, lift=5, \
         spindle=3000, coolant=on)"
    )
}

/// Statements put after the base that the reader refuses for what their
/// other fields say, each with the fault it is refused with.
fn refused() -> Vec<(String, Fault)> {
    let not_with = |field, entry| Fault::NotWith { field, entry };
    vec![
        (pocket("Flat", "ramp", ""), Fault::Missing("ramp")),
        (pocket("Flat", "helix", ", ramp=3"), Fault::Missing("helix")),
        (
            pocket("Flat", "plunge", ", ramp=3"),
            not_with("ramp", "plunge"),
        ),
        (
            pocket("Flat", "ramp", ", ramp=3, helix=4"),
            not_with("helix", "ramp"),
        ),
        (pocket("Flat", "plunge", ", chord=0.01"), Fault::NoCorner),
        (pocket("Bent", "plunge", ""), Fault::Missing("chord")),
        (
            pocket("Flat", "helix", ", ramp=3, helix=4"),
            Fault::Missing("chord"),
        ),
        (side("T1", "Boss", ""), Fault::Missing("chord")),
        (side("T1", "Pit", ", chord=0.01"), Fault::NoCorner),
        (side("T1", "Pit", ", entry=ramp"), Fault::Missing("ramp")),
        (side("T1", "Pit", ", ramp=3"), not_with("ramp", "plunge")),
        (
            side("T1", "Pit", ", entry=ramp, ramp=3, helix=4"),
            not_with("helix", "ramp"),
        ),
        (
            side("T1", "Pit", ", entry=helix, ramp=3, helix=4"),
            Fault::Missing("chord"),
        ),
        // Walls that lean are no walls a floor ends at, and stand on
        // none.
        (
            side("T1", "Lean", ", leave_wall=0.2"),
            Fault::Field("leave_wall".to_string()),
        ),
        (
            side("T1", "Lean", ", leave_floor=0.2"),
            Fault::Field("leave_floor".to_string()),
        ),
        (drill(", peck=2"), Fault::Missing("back")),
        (drill(", back=0.5"), Fault::Missing("peck")),
        (
            "setup Turned(offset=G55, sits=0 0 0, x=1 0 0)".to_string(),
            Fault::Missing("z"),
        ),
        (
            "setup Turned(offset=G55, sits=0 0 0, z=0 0 1)".to_string(),
            Fault::Missing("x"),
        ),
        (
            "surface Wall Extrude(loop=Square, low=-5, high=0, side=inside, within=Rim)"
                .to_string(),
            Fault::WithinInside,
        ),
        (
            "surface Wall Extrude(loop=Square, low=-5, high=0, side=outside, less=Post)"
                .to_string(),
            Fault::LessUnbounded,
        ),
        (
            walls("Square", "inside", ", chamfer=1, round=1"),
            Fault::NotBoth {
                one: "chamfer",
                other: "round",
            },
        ),
        (
            walls("Hole", "inside", ", point=118, chamfer=0.5"),
            Fault::NotBoth {
                one: "point",
                other: "chamfer",
            },
        ),
        (
            walls("Hole", "inside", ", round=0.5, point=118"),
            Fault::NotBoth {
                one: "point",
                other: "round",
            },
        ),
        (
            walls("Hole", "inside", ", point=118, foot_round=0.5"),
            Fault::PointedFoot,
        ),
        (
            walls("Hole", "inside", ", point=118, less=Post"),
            Fault::PointedLess,
        ),
        (walls("Square", "inside", ", point=118"), Fault::Pointed),
        (walls("Hole", "outside", ", point=118"), Fault::Pointed),
        (tool("Endmill", "neck_dia=4"), needs("neck_len", "neck_dia")),
        (
            tool("Ballmill", "neck_len=10"),
            needs("neck_dia", "neck_len"),
        ),
        (
            tool("Endmill", "neck_dia=4, neck_len=10"),
            needs("flute_len", "neck_dia"),
        ),
        (
            tool("Endmill", "shank_dia=6"),
            needs("flute_len", "shank_dia"),
        ),
        (tool("Drill", "point=118"), needs("flute_len", "point")),
        (
            tool("Endmill", "holder_nose_dia=20"),
            needs("stickout", "holder_nose_dia"),
        ),
        (
            tool("Endmill", "stickout=30, holder_body_dia=40"),
            needs("holder_nose_dia", "holder_body_dia"),
        ),
        (
            tool(
                "Drill",
                "stickout=30, holder_nose_dia=20, holder_nose_len=10",
            ),
            needs("holder_body_dia", "holder_nose_len"),
        ),
        (
            tool(
                "Endmill",
                "stickout=30, holder_nose_dia=20, holder_body_dia=40",
            ),
            needs("holder_nose_len", "holder_body_dia"),
        ),
        (
            tool(
                "CornerRounder",
                "radius=1, effective_dia=4, gauge_z=2, pilot=3.9, holder_nose_len=10",
            ),
            needs("stickout", "holder_nose_len"),
        ),
    ]
}

/// Walls of this loop with the tool on this side, and these fields.
fn walls(curve: &str, side: &str, extra: &str) -> String {
    format!("surface Wall Extrude(loop={curve}, low=-5, high=0, side={side}{extra})")
}

/// A tool of this kind 6 across, with these fields.
fn tool(kind: &str, fields: &str) -> String {
    format!("tool T9 {kind}(dia=6, {fields})")
}

/// A tool refused as needing a field beside another.
fn needs(field: &'static str, needed_by: &'static str) -> Fault {
    Fault::Tool(ToolError::Needs { field, needed_by })
}

/// The last statement of a text: its place, what it is written with,
/// and each of its fields with its text.
fn last(text: &str) -> (usize, &'static Takes, Vec<(String, String)>) {
    let found = placed(text).expect("the text is cut");
    let at = found.len() - 1;
    let (_, placed) = &found[at];
    let kind = placed.kind.as_ref().map(|k| k.text.as_str());
    let takes = TAKES
        .iter()
        .find(|t| t.line == placed.line && t.kind == kind)
        .expect("a statement of a kind listed");
    let fields = placed.fields.iter();
    let given = fields
        .map(|f| (f.name.clone(), f.value.text.clone()))
        .collect();
    (at, takes, given)
}

fn pairs(given: &[(String, String)]) -> Vec<(&str, &str)> {
    given
        .iter()
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect()
}

/// A value a field the rules call for may hold in the base.
fn value(field: &str) -> &'static str {
    match field {
        "chord" => "0.01",
        "ramp" => "3",
        "helix" => "4",
        "peck" => "2",
        "back" => "0.5",
        "x" => "1 0 0",
        "z" => "0 0 1",
        "within" => "Rim",
        "flute_len" => "20",
        "neck_dia" => "4",
        "neck_len" => "10",
        "stickout" => "30",
        "holder_nose_dia" => "20",
        "holder_nose_len" => "10",
        "holder_body_dia" => "40",
        other => panic!("no value for `{other}`"),
    }
}

#[test]
fn what_the_reader_refuses_a_statement_for_the_rules_name() {
    let project = Project::read(BASE).expect("the base reads");
    for (statement, fault) in refused() {
        let text = format!("{BASE}{statement}\n");
        let read = Project::read(&text).map_err(|e| e.fault);
        assert_eq!(read.err().as_ref(), Some(&fault), "{statement}");
        let (_, takes, given) = last(&text);
        let given = pairs(&given);
        let needs = takes.needs_given(&project, &given);
        let refuses = takes.refuses_given(&project, &given);
        match &fault {
            Fault::Missing(field) | Fault::Tool(ToolError::Needs { field, .. }) => {
                assert!(needs.contains(field), "{statement}: {needs:?}")
            }
            // Loops left out of the space outside walls are bounded by
            // the loop the walls stand inside.
            Fault::LessUnbounded => assert!(needs.contains(&"within"), "{statement}"),
            _ => {
                let field = fault.field().expect("the fault names a field");
                assert!(refuses.contains(&field), "{statement}: {refuses:?}");
            }
        }
    }
}

#[test]
fn a_statement_written_as_the_rules_say_reads() {
    let project = Project::read(BASE).expect("the base reads");
    for (statement, _) in refused() {
        let text = format!("{BASE}{statement}\n");
        let (at, takes, given) = last(&text);
        let given = pairs(&given);
        let has = |field: &str| given.iter().any(|(name, _)| *name == field);
        let needs = takes.needs_given(&project, &given);
        let refuses = takes.refuses_given(&project, &given);
        let mut fields: Vec<(&str, Option<&str>)> = Vec::new();
        fields.extend(
            needs
                .iter()
                .filter(|f| !has(f))
                .map(|f| (*f, Some(value(f)))),
        );
        fields.extend(refuses.iter().filter(|f| has(f)).map(|f| (*f, None)));
        let written = set_fields(&text, at, &fields);
        assert!(written.is_ok(), "{statement} {fields:?}: {written:?}");
    }
}

#[test]
fn what_reads_has_what_the_rules_say_it_needs_and_nothing_they_refuse() {
    for text in crate::tests::texts() {
        let project = Project::read(&text).expect("a case reads");
        let found = placed(&text).expect("a case is cut");
        for (_, placed) in &found {
            let kind = placed.kind.as_ref().map(|k| k.text.as_str());
            let Some(takes) = TAKES
                .iter()
                .find(|t| t.line == placed.line && t.kind == kind)
            else {
                continue;
            };
            let given: Vec<(&str, &str)> = placed
                .fields
                .iter()
                .map(|f| (f.name.as_str(), f.value.text.as_str()))
                .collect();
            let has = |field: &str| given.iter().any(|(name, _)| *name == field);
            for field in takes.needs_given(&project, &given) {
                assert!(has(field), "{field} at line {}", placed.first);
            }
            for field in takes.refuses_given(&project, &given) {
                assert!(!has(field), "{field} at line {}", placed.first);
            }
        }
    }
}

#[test]
fn fields_that_go_together_are_refused_alone_and_written_as_one() {
    let setup = TAKES
        .iter()
        .find(|t| t.line == Line::Setup)
        .expect("listed");
    assert_eq!(setup.together("x"), ["x", "z"]);
    assert_eq!(setup.together("z"), ["x", "z"]);
    assert!(setup.together("offset").is_empty());
    let drilling = TAKES
        .iter()
        .find(|t| t.line == Line::Run && t.kind == Some("Drill"))
        .expect("listed");
    assert_eq!(drilling.together("back"), ["peck", "back"]);
    // Each alone is refused, as needing the other.
    let setup_line = "setup Turned(offset=G55, sits=0 0 0)".to_string();
    for (takes, line) in [(setup, setup_line), (drilling, drill(""))] {
        let text = format!("{BASE}{line}\n");
        let at = placed(&text).expect("cut").len() - 1;
        for (_, _, group) in TOGETHER
            .iter()
            .filter(|(l, k, _)| *l == takes.line && *k == takes.kind)
        {
            for field in *group {
                let alone = set_fields(&text, at, &[(field, Some(value(field)))]);
                let Err(EditError::Read(e)) = alone else {
                    panic!("{field} alone: {alone:?}");
                };
                let other = group.iter().find(|f| *f != field).expect("a pair");
                assert_eq!(e.fault, Fault::Missing(other));
            }
        }
    }
}

#[test]
fn a_tools_fields_that_go_together_are_its_kinds() {
    let tool = |kind| {
        TAKES
            .iter()
            .find(|t| t.line == Line::Tool && t.kind == Some(kind))
            .expect("listed")
    };
    let endmill = tool("Endmill");
    assert_eq!(endmill.together("neck_len"), ["neck_dia", "neck_len"]);
    assert_eq!(
        endmill.together("holder_body_dia"),
        ["holder_nose_len", "holder_body_dia"]
    );
    assert!(endmill.together("holder_nose_dia").is_empty());
    assert!(endmill.together("flute_len").is_empty());
    assert_eq!(
        tool("TSlotCutter").together("neck_dia"),
        ["neck_dia", "neck_len"]
    );
    // A ground tool's form says where it narrows: it has no neck.
    let ground = tool("ChamferMill");
    assert!(ground.together("neck_dia").is_empty());
    assert_eq!(
        ground.together("holder_nose_len"),
        ["holder_nose_len", "holder_body_dia"]
    );
    // What a tool needs beside what is given, the fields it needs it by
    // filled in or not.
    let project = Project::read(BASE).expect("the base reads");
    let mut needs = endmill.needs_given(&project, &[("holder_nose_len", ""), ("neck_dia", "4")]);
    needs.sort_unstable();
    assert_eq!(needs, ["flute_len", "neck_dia", "neck_len"]);
    let mut needs = endmill.needs_given(&project, &[("holder_body_dia", "40")]);
    needs.sort_unstable();
    assert_eq!(
        needs,
        [
            "holder_body_dia",
            "holder_nose_dia",
            "holder_nose_len",
            "stickout"
        ]
    );
    assert!(tool("TSlotCutter")
        .needs_given(&project, &[("neck_dia", "8")])
        .is_empty());
    // Walls refuse what has no place beside what they say.
    let extrude = TAKES
        .iter()
        .find(|t| t.line == Line::Surface && t.kind == Some("Extrude"))
        .expect("listed");
    let refuses = |given: &[(&str, &str)]| {
        let mut refuses = extrude.refuses_given(&project, given);
        refuses.sort_unstable();
        refuses.dedup();
        refuses
    };
    assert_eq!(refuses(&[("chamfer", "1")]), ["point", "round"]);
    assert_eq!(
        refuses(&[("point", "118"), ("loop", "Hole"), ("side", "inside")]),
        ["chamfer", "foot_round", "less", "round", "within"]
    );
    assert_eq!(refuses(&[("loop", "Hole"), ("side", "inside")]), ["within"]);
    assert_eq!(refuses(&[("loop", "Square")]), ["point"]);
    assert_eq!(refuses(&[("side", "outside")]), ["point"]);
}

#[test]
fn a_setup_is_turned_in_one_write_and_back_again() {
    let text = format!("{BASE}setup Turned(offset=G55, sits=0 0 0)\n");
    let at = placed(&text).expect("cut").len() - 1;
    let turned = set_fields(&text, at, &[("x", Some("1 0 0")), ("z", Some("0 0 -1"))])
        .expect("x and z together read");
    assert!(turned.ends_with("setup Turned(offset=G55, sits=0 0 0, x=1 0 0, z=0 0 -1)\n"));
    let project = Project::read(&turned).expect("reads");
    let setup = project.setups.last().expect("a setup");
    assert!(setup.turned.is_some());
    // Turned another way, one field after the other would pass through
    // x and z the same, which does not read.
    let again = set_fields(&turned, at, &[("x", Some("0 0 -1")), ("z", Some("1 0 0"))])
        .expect("both written anew read");
    assert!(again.ends_with("x=0 0 -1, z=1 0 0)\n"));
    let back = set_fields(&again, at, &[("x", None), ("z", None)]).expect("both taken out");
    assert_eq!(back, text);
}

#[test]
fn several_fields_are_refused_as_one_does_not_stand() {
    let text = format!("{BASE}setup Turned(offset=G55, sits=0 0 0)\n");
    let at = placed(&text).expect("cut").len() - 1;
    assert_eq!(
        set_fields(&text, at, &[("x", Some("1 0 0, z=0 0 1"))]),
        Err(EditError::NotOneValue)
    );
    assert_eq!(
        set_fields(&text, at, &[("x", None)]),
        Err(EditError::NoSpot)
    );
    assert_eq!(
        set_fields(&text, at + 1, &[]),
        Err(EditError::NoStatement(at + 1))
    );
}

#[test]
fn a_pass_round_walls_has_the_words_for_stock_to_leave_that_its_walls_have() {
    let project = Project::read(BASE).expect("the base reads");
    let side = TAKES
        .iter()
        .find(|t| t.line == Line::Run && t.kind == Some("Side"))
        .expect("a kind of run");
    let refuses = |walls: &'static str| {
        let mut refuses = side.refuses_given(&project, &[("walls", walls)]);
        refuses.retain(|field| field.starts_with("leave"));
        refuses
    };
    // Walls that stand square are a floor's, and stand on one.
    assert_eq!(refuses("Pit"), ["leave"]);
    assert_eq!(refuses("Boss"), ["leave"]);
    // Walls that lean are neither.
    assert_eq!(refuses("Lean"), ["leave_wall", "leave_floor"]);
    // Before the walls are said, nothing is known of them.
    assert!(refuses("").is_empty());
    // Each reads where it has a place, and what a pass round walls that
    // stand square says as `leave` is read as what it leaves on them.
    let reads = |walls: &str, extra: &str| {
        Project::read(&format!(
            "{BASE}{}\n",
            super::tests::side("T1", walls, extra)
        ))
        .map(|p| p.runs[0].clone())
        .map_err(|e| e.fault)
    };
    let on_walls = reads("Pit", ", leave_wall=0.2, leave_floor=0.1").expect("reads");
    assert_eq!(on_walls.how.leave, Some(0.2));
    assert_eq!(reads("Pit", ", leave=0.2, leave_floor=0.1"), Ok(on_walls));
    assert_eq!(
        reads("Pit", ", leave=0.2, leave_wall=0.2"),
        Err(Fault::Twice("leave_wall".to_string()))
    );
    let leaning = reads("Lean", ", leave=0.2").expect("reads");
    assert_eq!(leaning.how.leave, Some(0.2));
}
