//! A project's `version` line, and its old words, read as the words that
//! took their place.

use super::*;

/// A face to cut, written with nothing old.
const FACE: &str = "\
# A block faced.
units mm
stock Box(w=100, l=100, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10, flute_len=22)
setup Top(offset=G54, sits=0 0 0)
frame Top(origin=0 0 -1, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Top, 0 0, 100 0, 100 100, 0 100)
surface Deck Region(loop=Rim)
run Face(setup=Top, tool=T1, on=Deck, stepover=6, stepdown=2, feed=800, plunge=300,
         lift=5, spindle=3000, coolant=off)
";

/// What a text says, without where it stands in the text.
fn said(text: &str) -> (Vec<NamedTool>, Vec<Run>, usize) {
    let mut p = Project::read(text).expect("the text reads");
    p.runs.iter_mut().for_each(|run| run.line = 0);
    (p.tools, p.runs, p.statements.len())
}

fn fault(text: &str) -> Option<(usize, Fault)> {
    Project::read(text).err().map(|e| (e.line, e.fault))
}

#[test]
fn a_text_with_its_version_says_what_it_says_without() {
    let with = format!("version 1\n{FACE}");
    assert_eq!(said(&with), said(FACE));
    // It is no statement of the project, and may stand anywhere.
    let below = format!("{FACE}version 1  # the first\n");
    assert_eq!(said(&below), said(FACE));
    let first = &Project::read(&with).expect("reads").statements[0];
    assert_eq!((first.line, first.first), (Line::Units, 3));
    // The comment over the units is still theirs.
    let commented = Project::read(&with).expect("reads");
    assert_eq!(commented.comments[0], ["A block faced."]);
    // The smallest project says its version, the one this build writes.
    assert!(NEW.starts_with(&format!("version {}\n", crate::read::VERSION)));
    assert!(Project::read(NEW).is_ok());
}

#[test]
fn a_version_later_than_this_build_reads_is_refused_before_anything_else() {
    let newer = |version: &str| {
        Some((
            1,
            Fault::Newer {
                version: version.to_string(),
                newest: 1,
            },
        ))
    };
    assert_eq!(fault(&format!("version 2\n{FACE}")), newer("2"));
    assert_eq!(
        fault(&format!("version 99999999999999999999\n{FACE}")),
        newer("99999999999999999999")
    );
    // Whatever else it says, in words this build may not know.
    assert_eq!(fault("version 2\nshape Rim Spline(\n"), newer("2"));
    assert_eq!(fault("version 2\nunits furlong\n"), newer("2"));
    let e = Project::read("version 3\nunits mm\n").expect_err("refused");
    assert_eq!(
        e.to_string(),
        "line 1: this is written as version 3, and this build reads no later than version 1"
    );
}

#[test]
fn a_version_line_is_one_whole_number_said_once() {
    let written = |line| Some((line, Fault::Written("version 1")));
    for bad in [
        "version",
        "version one",
        "version 0",
        "version 1 2",
        "version -1",
        "version 1.0",
    ] {
        assert_eq!(fault(&format!("{bad}\n{FACE}")), written(1), "{bad}");
    }
    assert_eq!(fault(&format!("version 1(a=1)\n{FACE}")), written(1));
    assert_eq!(
        fault(&format!("version 1\n{FACE}version 1\n")),
        Some((12, Fault::Twice("version".to_string())))
    );
}

#[test]
fn a_change_keeps_the_version_line_and_puts_none_in() {
    let with = format!("version 1\n{FACE}");
    let tool = Project::read(&with)
        .expect("reads")
        .statement(Line::Tool, 0)
        .expect("a tool");
    let changed = set(&with, tool, Spot::Field("dia"), "12").expect("set");
    assert_eq!(changed, with.replacen("dia=10", "dia=12", 1));
    let changed = set(FACE, tool, Spot::Field("dia"), "12").expect("set");
    assert_eq!(changed, FACE.replacen("dia=10", "dia=12", 1));
    // What is put in over the first statement stands under the version.
    let put = insert_before(&with, 0, "tool T2 Endmill(dia=6)").expect("put in");
    assert!(put.starts_with("version 1\n"), "{put}");
    assert_eq!(said(&put).0.len(), 2);
    let gone = remove_statement(&with, tool + 5).expect("the run is taken out");
    assert!(gone.starts_with("version 1\n"), "{gone}");
}

/// The text written with the old words the tests' table holds.
fn old() -> String {
    let old = FACE
        .replacen(
            "tool T1 Endmill(dia=10",
            "was_tool T1 WasEndmill(was_dia=10",
            1,
        )
        .replacen("feed=800", "was_feed=800", 1);
    assert_ne!(old, FACE);
    old
}

#[test]
fn an_old_word_is_read_as_the_word_that_took_its_place() {
    let old = old();
    assert_eq!(said(&old), said(FACE));
    // What a statement says is said in the new words, each value on the
    // bytes the text holds it on.
    let project = Project::read(&old).expect("reads");
    let tool = &project.statements[project.statement(Line::Tool, 0).expect("a tool")];
    assert_eq!(tool.line, Line::Tool);
    let kind = tool.kind.as_ref().expect("a kind");
    assert_eq!(
        (kind.text.as_str(), &old[kind.at.clone()]),
        ("Endmill", "WasEndmill")
    );
    let name = tool.name.as_deref();
    assert_eq!(name, Some("T1"));
    let dia = &tool.fields[0];
    assert_eq!(
        (dia.name.as_str(), &old[dia.value.at.clone()]),
        ("dia", "10")
    );
    let len = &tool.fields[1];
    assert_eq!(
        (len.name.as_str(), &old[len.value.at.clone()]),
        ("flute_len", "22")
    );
    let run = &project.statements[project.statement(Line::Run, 0).expect("a run")];
    assert!(run.fields.iter().any(|f| f.name == "feed"));
    assert!(run.fields.iter().all(|f| f.name != "was_feed"));
}

#[test]
fn an_old_word_is_old_only_where_its_table_says() {
    // A field of one kind of run is no field of another, nor of a tool.
    let run = &FACE[FACE.find("run Face").expect("a run")..];
    let pocket = FACE.replacen(
        run,
        "run Pocket(setup=Top, tool=T1, floor=Deck, stepover=4, stepdown=5, direction=climb,
           entry=plunge, was_feed=800, plunge=300, lift=5, spindle=3000, coolant=off)\n",
        1,
    );
    assert_eq!(fault(&pocket), Some((9, Fault::Missing("feed"))));
    assert!(Project::read(&pocket.replacen("was_feed", "feed", 1)).is_ok());
    assert_eq!(
        fault(&FACE.replacen("flute_len=22", "was_feed=22", 1)),
        Some((4, Fault::Field("was_feed".to_string())))
    );
    // A kind word is one only before the bracket of its own line.
    assert!(matches!(
        fault(&FACE.replacen("stock Box", "stock WasEndmill", 1)),
        Some((3, Fault::Kind { .. }))
    ));
    let named = FACE.replace("T1", "WasEndmill");
    assert!(matches!(fault(&named), Some((4, Fault::ToolName(_)))));
    // Said under its old name and its new one, a field is said twice.
    assert_eq!(
        fault(&FACE.replacen("flute_len=22", "was_dia=9", 1)),
        Some((4, Fault::Twice("dia".to_string())))
    );
}

#[test]
fn a_change_writes_every_old_word_as_the_word_that_took_its_place() {
    let old = old();
    let tool = Project::read(&old)
        .expect("reads")
        .statement(Line::Tool, 0)
        .expect("a tool");
    // One value changed: the old words are written anew with it, and
    // every other byte stays.
    let changed = set(&old, tool, Spot::Field("flute_len"), "25").expect("set");
    assert_eq!(changed, FACE.replacen("flute_len=22", "flute_len=25", 1));
    // The value of a field that stands under its old name, and a kind.
    let changed = set(&old, tool, Spot::Field("dia"), "12").expect("set");
    assert_eq!(changed, FACE.replacen("dia=10", "dia=12", 1));
    let changed = set(&old, tool, Spot::Kind, "Ballmill").expect("set");
    assert_eq!(changed, FACE.replacen("Endmill", "Ballmill", 1));
    // So with every other change.
    let put = insert_field(&old, tool, "stickout", "40").expect("put in");
    assert_eq!(
        put,
        insert_field(FACE, tool, "stickout", "40").expect("put in")
    );
    let gone = remove_field(&old, tool, "flute_len").expect("taken out");
    assert_eq!(
        gone,
        remove_field(FACE, tool, "flute_len").expect("taken out")
    );
    let run = tool + 5;
    let gone = remove_statement(&old, run).expect("taken out");
    assert_eq!(gone, remove_statement(FACE, run).expect("taken out"));
    // A text with nothing old is given back with only the change.
    assert_eq!(crate::read::modern(FACE), FACE);
    assert_eq!(crate::read::modern(&old), FACE);
}
