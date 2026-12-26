use bedev_project::{Holds, Project, TAKES};

use super::*;
use crate::edit::tests::Bench;
use crate::words;

/// A pocket in a block, and what a run that clears it needs but a tool.
const BARE: &str = "units mm
stock Box(w=80, l=60, h=20, x=0, y=0, z=0)
setup Top(offset=G54, sits=0 0 0)
frame Deep(origin=0 0 -12, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deep
    15 10
    65 10
    65 50
    15 50
)
curve Hole Circle(frame=Deep, centre=20 20, dia=5)
curve Other Circle(frame=Deep, centre=40 20, dia=5)
surface Floor Region(loop=Rim)
surface Walls Extrude(loop=Rim, low=0, high=12, side=inside)
";

const TOOL: &str = "tool T5 Endmill(dia=10.0)\n";

const RUN: &str = "run Pocket(setup=Top, tool=T5, floor=Floor, stepover=4.0, stepdown=5,
           direction=climb, entry=plunge, feed=800, plunge=300, lift=5,
           spindle=3000, coolant=on)
";

fn takes(line: Line, kind: &str) -> &'static Takes {
    let mut all = TAKES.iter();
    let found = all.find(|t| t.line == line && t.kind.unwrap_or("") == kind);
    found.expect("listed")
}

fn act(bench: &mut Bench, act: Act) {
    bench.window.update(Message::Add(act));
}

fn begin(bench: &mut Bench, line: Line, kind: &str) {
    act(bench, Act::Open);
    act(bench, Act::Kind(takes(line, kind)));
}

fn field(bench: &mut Bench, name: &'static str, typed: &str) {
    act(bench, Act::Typed(Part::Field(name), typed.to_string()));
}

fn form(bench: &Bench) -> &Form {
    match &bench.window.mode.adding().expect("one is put in").stage {
        Stage::Filling(form) => form,
        Stage::Choosing { .. } => panic!("no kind is chosen"),
        Stage::Kept(_) => panic!("the library's tools are being chosen"),
    }
}

/// Where the statement was refused, and why.
fn refused(bench: &Bench) -> (Option<Part>, String) {
    let adding = bench.window.mode.adding().expect("one is put in");
    adding.refused.clone().expect("it is refused")
}

/// Puts the statement in, has it tried, and says whether it was asked for.
fn put(bench: &mut Bench) -> bool {
    act(bench, Act::Put);
    bench.work()
}

/// Fills in a run that clears the floor, but for its tool.
fn pocket(bench: &mut Bench) {
    begin(bench, Line::Run, "Pocket");
    for (name, typed) in [
        ("setup", "Top"),
        ("floor", "Floor"),
        ("stepover", "4.0"),
        ("stepdown", "5"),
        ("direction", "climb"),
        ("entry", "plunge"),
        ("feed", "800"),
        ("plunge", "300"),
        ("lift", "5"),
        ("spindle", "3000"),
        ("coolant", "on"),
    ] {
        field(bench, name, typed);
    }
}

fn offered(bench: &Bench, part: Part) -> Vec<String> {
    let offers = form(bench).offers(part, bench.window.entries(), bench.window.project());
    offers.into_iter().map(|offer| offer.text).collect()
}

#[test]
fn a_tool_and_a_run_filled_in_are_put_in_as_they_would_be_written() {
    let mut bench = Bench::open("add", BARE);
    begin(&mut bench, Line::Tool, "Endmill");
    assert_eq!(form(&bench).name, "T1");
    act(&mut bench, Act::Typed(Part::Name, "T5".to_string()));
    field(&mut bench, "dia", " 10.0 ");
    assert!(put(&mut bench));
    assert!(bench.window.mode.adding().is_none());
    bench.reload();
    // It stands among what is read before what comes after it, and is
    // chosen.
    let stock = "stock Box(w=80, l=60, h=20, x=0, y=0, z=0)\n";
    let held = BARE.replace(stock, &format!("{stock}{TOOL}"));
    assert_eq!(bench.disk(), held);
    assert_eq!(bench.label(), Some("T5"));

    pocket(&mut bench);
    field(&mut bench, "tool", "T5");
    assert!(put(&mut bench));
    assert_eq!(bench.disk(), format!("{held}{RUN}"));
}

#[test]
fn every_kind_begun_is_the_statement_it_begins() {
    let bench = Bench::open("add-kinds", BARE);
    let entries = bench.window.entries();
    for takes in addable(|line| line != Line::Machine) {
        let mut form = Form::of(takes, entries);
        for field in &mut form.fields {
            field.typed = "1".to_string();
        }
        form.value = "mill.machine".to_string();
        let text = form.text();
        let name = if takes.named { &form.name[..] } else { "" };
        let filled: Vec<String> = takes.needs.iter().map(|f| format!("{f}=1")).collect();
        let begun = takes.begun(name);
        let wanted = match begun.split_once('(') {
            Some((words, _)) => format!("{words}({})", filled.join(", ")),
            None => "machine \"mill.machine\"".to_string(),
        };
        let one_line: Vec<&str> = text.split_whitespace().collect();
        assert_eq!(one_line.join(" "), wanted);
        assert!(text.lines().all(|line| line.chars().count() <= WIDE));
    }
}

#[test]
fn what_is_not_filled_in_is_marked_and_nothing_is_asked_for() {
    let mut bench = Bench::open("add-lacking", BARE);
    pocket(&mut bench);
    for empty in ["feed", "lift"] {
        field(&mut bench, empty, " ");
    }
    assert!(!put(&mut bench));
    let adding = bench.window.mode.adding().unwrap();
    let lacking = ["tool", "feed", "lift"].map(Part::Field);
    assert_eq!(adding.lacking, lacking);
    assert_eq!(adding.give, Some((lacking[0], false)));
    let why = "`tool` is not given".to_string();
    assert_eq!(refused(&bench), (Some(lacking[0]), why));
    // What is filled in is marked no longer.
    field(&mut bench, "tool", "T5");
    let adding = bench.window.mode.adding().unwrap();
    assert_eq!(adding.lacking, lacking[1..]);
    assert!(adding.refused.is_none());
    assert_eq!(bench.disk(), BARE);
}

#[test]
fn a_value_is_offered_and_never_filled_in() {
    let text = format!("{BARE}{TOOL}{RUN}{}", RUN.replace("800", "650"));
    let mut bench = Bench::open("add-offers", &text);
    begin(&mut bench, Line::Run, "Pocket");
    assert!(form(&bench).fields.iter().all(|f| f.typed.is_empty()));
    assert_eq!(offered(&bench, Part::Field("feed")), ["650", "800"]);
    assert_eq!(offered(&bench, Part::Field("lift")), ["5"]);
    assert_eq!(offered(&bench, Part::Field("setup")), ["Top"]);
    assert_eq!(offered(&bench, Part::Field("floor")), ["Floor"]);
    assert_eq!(
        offered(&bench, Part::More),
        ["ramp", "helix", "chord", "leave_floor", "leave_wall"]
    );
    act(
        &mut bench,
        Act::Take(Part::Field("feed"), "650".to_string()),
    );
    assert_eq!(form(&bench).typed(Part::Field("feed")), Some("650"));
    act(&mut bench, Act::Abandon);

    // What another kind of run has is not offered.
    begin(&mut bench, Line::Run, "Side");
    assert!(offered(&bench, Part::Field("feed")).is_empty());
    assert_eq!(offered(&bench, Part::Field("walls")), ["Walls"]);
}

#[test]
fn a_field_that_names_several_takes_one_after_another() {
    let mut bench = Bench::open("add-several", BARE);
    begin(&mut bench, Line::Run, "Drill");
    let holes = Part::Field("holes");
    assert_eq!(offered(&bench, holes), ["Hole", "Other"]);
    let mut now = |act_: Act| {
        act(&mut bench, act_);
        form(&bench).typed(holes).unwrap().to_string()
    };
    let take = |name: &str| Act::Take(holes, name.to_string());
    assert_eq!(now(take("Other")), "Other");
    assert_eq!(now(take("Hole")), "Other Hole");
    assert_eq!(now(take("Other")), "Hole");
    // What is half typed gives way to what is pressed.
    assert_eq!(now(Act::Typed(holes, "Hole ot".to_string())), "Hole ot");
    assert_eq!(now(take("Other")), "Hole Other");
    // The arrows fill in the last, and none a second time.
    assert_eq!(now(Act::Typed(holes, "Hole ".to_string())), "Hole ");
    assert_eq!(now(Act::Offer { on: true }), "Hole Other");
    assert_eq!(now(Act::Offer { on: true }), "Hole Other");
}

#[test]
fn the_arrows_go_through_what_is_offered() {
    let mut bench = Bench::open("add-arrows", BARE);
    begin(&mut bench, Line::Surface, "Region");
    let looped = Part::Field("loop");
    bench.window.mode.adding_mut().unwrap().give(looped, false);
    let mut go = |on| {
        act(&mut bench, Act::Offer { on });
        form(&bench).typed(looped).unwrap().to_string()
    };
    let went: Vec<String> = [true, true, true, true, false].map(&mut go).to_vec();
    assert_eq!(went, ["Rim", "Hole", "Other", "Rim", "Other"]);
}

#[test]
fn a_fault_is_said_beside_the_field_it_names() {
    let text = format!("{BARE}{TOOL}");
    let mut bench = Bench::open("add-faults", &text);
    pocket(&mut bench);
    for (name, wrong, right) in [
        ("tool", "T9", "T5"),
        ("floor", "Walls", "Floor"),
        ("direction", "clim", "climb"),
        ("feed", "fast", "800"),
        ("lift", "5, leave=1", "5"),
        ("spindle", "3000)", "3000"),
    ] {
        field(&mut bench, name, "T5");
        field(&mut bench, "tool", "T5");
        field(&mut bench, name, wrong);
        act(&mut bench, Act::Put);
        bench.work();
        let (at, why) = refused(&bench);
        assert_eq!(at, Some(Part::Field(name)), "{why}");
        assert!(!why.starts_with("line "), "{why}");
        field(&mut bench, name, right);
        assert!(bench.window.mode.adding().unwrap().refused.is_none());
    }
    assert_eq!(bench.disk(), text);

    // A field needed by what another says is in before anything is put
    // in, and left empty it is not passed over.
    field(&mut bench, "entry", "helix");
    let ramp = Part::Field("ramp");
    assert_eq!(form(&bench).typed(ramp), Some(""));
    assert!(!put(&mut bench));
    assert_eq!(
        refused(&bench),
        (Some(ramp), "`ramp` is not given".to_string())
    );
    // One that has no use there says so, and is taken away again.
    field(&mut bench, "ramp", "3");
    field(&mut bench, "entry", "plunge");
    assert!(put(&mut bench));
    assert_eq!(refused(&bench).0, Some(ramp));
    act(&mut bench, Act::Drop("ramp"));
    assert!(form(&bench).field("ramp").is_none());
    assert!(put(&mut bench));
    assert_eq!(bench.disk(), format!("{text}{RUN}"));
}

#[test]
fn a_name_is_free_and_one_that_is_taken_is_refused_at_the_name() {
    let text = format!("{BARE}{TOOL}frame Frame1(origin=0 0 0, normal=0 0 1, u=1 0 0)\n");
    let mut bench = Bench::open("add-names", &text);
    for (line, kind, name) in [
        (Line::Tool, "Drill", "T6"),
        (Line::Setup, "", "Setup1"),
        (Line::Frame, "", "Frame2"),
        (Line::Curve, "Circle", "Circle1"),
        (Line::Surface, "Region", "Region1"),
    ] {
        begin(&mut bench, line, kind);
        assert_eq!(form(&bench).name, name);
        act(&mut bench, Act::Abandon);
    }
    begin(&mut bench, Line::Tool, "Drill");
    field(&mut bench, "dia", "5");
    for wrong in ["T5", "Drill", "T 7"] {
        act(&mut bench, Act::Typed(Part::Name, wrong.to_string()));
        assert!(put(&mut bench));
        assert_eq!(refused(&bench).0, Some(Part::Name), "{wrong}");
    }
}

#[test]
fn a_loop_is_drawn_row_by_row() {
    let mut bench = Bench::open("add-rows", BARE);
    begin(&mut bench, Line::Curve, "Loop");
    field(&mut bench, "frame", "Deep");
    for (at, row) in ["0 0", "30 0", "30 x", "0 30"].iter().enumerate() {
        act(&mut bench, Act::Typed(Part::Row(at), row.to_string()));
        assert_eq!(form(&bench).rows.len(), at + 2);
        // From a row Enter goes to the next.
        act(&mut bench, Act::Enter(Part::Row(at)));
        let adding = bench.window.mode.adding().unwrap();
        assert_eq!(adding.at, Part::Row(at + 1));
    }
    assert!(put(&mut bench));
    assert_eq!(refused(&bench).0, Some(Part::Row(2)));
    act(&mut bench, Act::Typed(Part::Row(2), "30 30".to_string()));
    // From the empty one after them it puts the loop in.
    act(&mut bench, Act::Enter(Part::Row(4)));
    assert!(bench.work());
    let read = Project::read(&bench.disk()).unwrap();
    assert_eq!(read.curves[3].name, "Loop1");
    let drawn = "curve Loop1 Loop(frame=Deep\n    0 0\n    30 0\n    30 30\n    0 30\n)\n";
    assert!(bench.disk().contains(drawn));
}

#[test]
fn a_run_is_put_in_after_every_other_unless_one_is_chosen() {
    let second = RUN.replace("800", "650");
    let text = format!("{BARE}{TOOL}{RUN}{second}");
    let bench = Bench::open("add-place", &text);
    let entries = bench.window.entries();
    let first = outline::nth(entries, Line::Run, 0).unwrap();
    let run = takes(Line::Run, "Pocket");
    assert_eq!(under(run, entries, Some(first)), Some(first));
    assert_eq!(under(run, entries, Some(0)), Some(first + 1));
    assert_eq!(under(run, entries, None), Some(first + 1));
    // A setup stands after the setups, wherever a run is chosen.
    let setup = takes(Line::Setup, "");
    assert_eq!(under(setup, entries, Some(first)), Some(2));
    // With no machine, one stands under the unit.
    assert_eq!(under(takes(Line::Machine, ""), entries, None), Some(0));
}

#[test]
fn a_field_is_brought_in_by_what_it_is_called() {
    let mut bench = Bench::open("add-more", BARE);
    begin(&mut bench, Line::Tool, "Endmill");
    let mut bring = |typed: &str| {
        act(&mut bench, Act::Typed(Part::More, typed.to_string()));
        act(&mut bench, Act::Enter(Part::More));
        let adding = bench.window.mode.adding().unwrap();
        (adding.at, adding.refused.is_some())
    };
    assert_eq!(bring("flute_len"), (Part::Field("flute_len"), false));
    // Part of a name will do when it is part of one alone.
    assert_eq!(bring("stick"), (Part::Field("stickout"), false));
    assert_eq!(bring("holder"), (Part::Field("holder"), false));
    assert_eq!(bring("neck"), (Part::More, true));
    assert_eq!(bring("radius"), (Part::Field("corner_radius"), false));
    assert_eq!(bring("angle"), (Part::More, true));
    let brought: Vec<&str> = form(&bench).fields.iter().map(|f| f.name).collect();
    assert_eq!(
        brought,
        ["dia", "flute_len", "stickout", "holder", "corner_radius"]
    );
}

#[test]
fn opening_another_project_drops_what_is_being_put_in() {
    let mut bench = Bench::open("add-opened", BARE);
    begin(&mut bench, Line::Tool, "Endmill");
    let part = match &bench.window.project.show {
        crate::Show::Part(part) => part.clone(),
        crate::Show::Solids(_) => panic!("no part"),
    };
    let said: Arc<[String]> = Arc::new([]);
    let path = std::path::PathBuf::from("/work/b.part");
    bench.window.update(Message::Opened(part, path, said));
    assert!(bench.window.mode.adding().is_none());
}

#[test]
fn the_keyboard_comes_back_to_what_last_had_it() {
    let mut bench = Bench::open("add-back", BARE);
    begin(&mut bench, Line::Tool, "Drill");
    act(&mut bench, Act::Take(Part::Field("dia"), "3".to_string()));
    let adding = bench.window.mode.adding_mut().expect("one is put in");
    adding.operations();
    assert_eq!(adding.give, None);
    // Nothing here has the keyboard, as after a press beside the fields.
    let tab = Key::Named(Named::Tab);
    let said = bench.window.key(&tab, Modifiers::empty(), false);
    assert!(matches!(said, Some(Message::Add(Act::Back))));
    act(&mut bench, Act::Back);
    let adding = bench.window.mode.adding().expect("one is put in");
    assert_eq!(adding.give, Some((Part::Field("dia"), true)));
}

#[test]
fn one_asked_for_twice_goes_in_once() {
    let mut bench = Bench::open("add-twice", &BARE.replace("setup", &format!("{TOOL}setup")));
    pocket(&mut bench);
    field(&mut bench, "tool", "T5");
    act(&mut bench, Act::Put);
    act(&mut bench, Act::Put);
    assert!(bench.work());
    assert!(!bench.work());
    assert_eq!(bench.disk().matches("run Pocket").count(), 1);
}

#[test]
fn run_for_surface_or_circle_narrows_kinds_and_prefills_only_the_target() {
    let mut bench = Bench::open("add-run-for", BARE);

    // Region narrows to Face and Pocket, and choosing Pocket fills `floor=Deck`
    // while leaving every other field empty.
    act(
        &mut bench,
        Act::RunFor {
            target: "Deck".to_string(),
            line: Line::Surface,
            kind: "Region".to_string(),
            given: Vec::new(),
            run: None,
        },
    );
    let Stage::Choosing { kinds, .. } = &bench.window.mode.adding().unwrap().stage else {
        panic!("expected Choosing for Region");
    };
    let names: Vec<_> = kinds.iter().filter_map(|t| t.kind).collect();
    assert_eq!(names, ["Face", "Pocket"]);
    let pocket_takes = kinds
        .iter()
        .copied()
        .find(|t| t.kind == Some("Pocket"))
        .unwrap();
    act(&mut bench, Act::Kind(pocket_takes));
    let Stage::Filling(form) = &bench.window.mode.adding().unwrap().stage else {
        panic!("expected Filling after picking Pocket");
    };
    assert_eq!(form.typed(Part::Field("floor")), Some("Deck"));
    assert_eq!(form.typed(Part::Field("setup")), Some(""));
    assert_eq!(form.typed(Part::Field("tool")), Some(""));

    // Circle narrows to the kinds that may cut in one, or goes straight to
    // the form when that is one kind; Drill fills `holes=H1` and nothing
    // else.
    act(&mut bench, Act::Abandon);
    act(
        &mut bench,
        Act::RunFor {
            target: "H1".to_string(),
            line: Line::Curve,
            kind: "Circle".to_string(),
            given: Vec::new(),
            run: None,
        },
    );
    let may = runs_for(Line::Curve, "Circle");
    let drill = crate::properties::drill().expect("a Drill may cut in a Circle");
    assert!(may.contains(&drill));
    if let Stage::Choosing { kinds, .. } = &bench.window.mode.adding().unwrap().stage {
        assert!(may.len() > 1);
        assert_eq!(kinds, &may);
        act(&mut bench, Act::Kind(drill));
    } else {
        assert_eq!(may, [drill]);
    }
    let Stage::Filling(form) = &bench.window.mode.adding().unwrap().stage else {
        panic!("expected Filling for Circle");
    };
    assert_eq!(form.takes.kind, Some("Drill"));
    assert_eq!(form.typed(Part::Field("holes")), Some("H1"));
    assert_eq!(form.typed(Part::Field("setup")), Some(""));
}

#[test]
fn a_run_of_a_kind_named_is_filled_in_at_once_with_what_it_is_begun_with() {
    let mut bench = Bench::open("add-run-of-kind", BARE);
    let pocket = runs_for(Line::Surface, "Region")
        .into_iter()
        .find(|takes| takes.kind == Some("Pocket"))
        .unwrap();
    act(
        &mut bench,
        Act::RunFor {
            target: "Deck".to_string(),
            line: Line::Surface,
            kind: "Region".to_string(),
            given: vec![("setup", "Top".to_string())],
            run: Some(pocket),
        },
    );
    let Stage::Filling(form) = &bench.window.mode.adding().unwrap().stage else {
        panic!("a kind named is filled in at once");
    };
    assert_eq!(form.takes.kind, Some("Pocket"));
    assert_eq!(form.typed(Part::Field("floor")), Some("Deck"));
    assert_eq!(form.typed(Part::Field("setup")), Some("Top"));
    assert_eq!(form.typed(Part::Field("tool")), Some(""));

    // A kind that may not cut in it begins nothing.
    act(&mut bench, Act::Abandon);
    let drill = crate::properties::drill().unwrap();
    act(
        &mut bench,
        Act::RunFor {
            target: "Deck".to_string(),
            line: Line::Surface,
            kind: "Region".to_string(),
            given: Vec::new(),
            run: Some(drill),
        },
    );
    assert!(bench.window.mode.adding().is_none());
}

/// Every field a statement of this kind may have, those it needs first.
fn every_field(takes: &Takes) -> impl Iterator<Item = &'static str> {
    takes.needs.iter().chain(takes.may).copied()
}

#[test]
fn the_form_of_each_kind_has_the_fields_the_project_says_and_what_they_hold() {
    let bench = Bench::open("add-takes", BARE);
    let entries = bench.window.entries();
    let all = addable(|_| false);
    assert_eq!(all.len(), TAKES.len());
    for takes in all {
        let mut form = Form::of(takes, entries);
        let begun: Vec<&str> = form.fields.iter().map(|field| field.name).collect();
        assert_eq!(begun, takes.needs, "{takes:?}");
        for name in takes.may {
            assert_eq!(form.bring(name), Some(Part::Field(name)), "{takes:?}");
        }
        assert_eq!(form.may().next(), None, "{takes:?}");
        for field in every_field(takes) {
            let given = form.field(field).expect("brought in");
            assert_eq!(Some(given.holds), takes.holds(field), "{takes:?} {field}");
            assert_eq!(given.hint, hint(field, given.holds), "{takes:?} {field}");
        }
        // A circle's centre is a place on its frame's plane, and its
        // thread is not: each says how it is written.
        if takes.kind == Some("Circle") {
            let hint = |field| form.field(field).map(|given| given.hint.as_str());
            assert_eq!(hint("centre"), Some("u v"));
            assert_eq!(hint("thread"), Some("dia pitch"));
        }
    }
}

#[test]
fn a_field_that_names_things_offers_those_the_project_says_it_may() {
    let bench = Bench::open("add-may-name", &format!("{BARE}{TOOL}"));
    let entries = bench.window.entries();
    for takes in &TAKES {
        let form = Form::of(takes, entries);
        for field in takes.needs {
            let Some(Holds::Names(names)) = takes.holds(field) else {
                continue;
            };
            let offers = form.offers(Part::Field(field), entries, None);
            let may: Vec<&str> = entries
                .iter()
                .filter(|e| e.placed.line == names.line)
                .filter(|e| names.allows(e.placed.kind.as_ref().map(|k| k.text.as_str())))
                .filter_map(|e| e.placed.name.as_deref())
                .collect();
            let offered: Vec<&str> = offers.iter().map(|offer| offer.text.as_str()).collect();
            assert_eq!(offered, may, "{takes:?} {field}");
        }
    }
}

#[test]
fn a_field_of_words_offers_its_words_and_not_what_was_used() {
    let text = format!("{BARE}{TOOL}{RUN}");
    let mut bench = Bench::open("add-words", &text);
    begin(&mut bench, Line::Run, "Pocket");
    assert_eq!(
        offered(&bench, Part::Field("direction")),
        ["climb", "conventional"]
    );
    assert_eq!(
        offered(&bench, Part::Field("entry")),
        ["plunge", "ramp", "helix"]
    );
    assert_eq!(offered(&bench, Part::Field("coolant")), ["on", "off"]);
    assert_eq!(
        form(&bench).field("direction").unwrap().hint,
        "climb / conventional"
    );
    let entry = Part::Field("entry");
    act(&mut bench, Act::Take(entry, "ramp".to_string()));
    assert_eq!(form(&bench).typed(entry), Some("ramp"));
    act(&mut bench, Act::Abandon);
    begin(&mut bench, Line::Surface, "Extrude");
    assert_eq!(offered(&bench, Part::Field("side")), ["inside", "outside"]);

    // Every field of words, of every kind, offers just its words.
    let entries = bench.window.entries();
    let mut seen = 0;
    for takes in &TAKES {
        let mut form = Form::of(takes, entries);
        for field in every_field(takes) {
            let Some(Holds::Words(words)) = takes.holds(field) else {
                continue;
            };
            seen += 1;
            form.bring(field);
            let offers = form.offers(Part::Field(field), entries, None);
            let offered: Vec<&str> = offers.iter().map(|offer| offer.text.as_str()).collect();
            assert_eq!(offered, words, "{takes:?} {field}");
        }
    }
    assert!(seen >= 4);
}

#[test]
fn what_a_project_has_once_is_offered_only_while_it_lacks_it() {
    let lines = |has: &[Line]| {
        let mut lines: Vec<Line> = addable(|line| has.contains(&line))
            .iter()
            .map(|takes| takes.line)
            .collect();
        lines.dedup();
        lines
    };
    assert_eq!(lines(&Line::ALL), Line::ALL[3..]);
    assert_eq!(lines(&[Line::Units, Line::Stock])[0], Line::Machine);
}

#[test]
fn what_would_not_stand_as_one_value_is_crooked() {
    let mut bench = Bench::open("add-crooked", BARE);
    begin(&mut bench, Line::Tool, "Endmill");
    for value in ["5", "climb", "0 0 1", "H1 H2", "\"ER20\""] {
        field(&mut bench, "dia", value);
        assert_eq!(form(&bench).crooked(), None, "{value}");
    }
    for value in ["5, lift=2", "5)", "5 # fast", "(5"] {
        field(&mut bench, "dia", value);
        assert_eq!(form(&bench).crooked(), Some(Part::Field("dia")), "{value}");
    }
    field(&mut bench, "dia", "5");
    act(&mut bench, Act::Abandon);
    begin(&mut bench, Line::Curve, "Loop");
    for row in ["20 20", "arc 1 2 ccw", "twenty"] {
        act(&mut bench, Act::Typed(Part::Row(0), row.to_string()));
        assert_eq!(form(&bench).crooked(), None, "{row}");
    }
    for row in ["20 20, 30 30", "20 20)", "frame=Deck", "20 # 20"] {
        act(&mut bench, Act::Typed(Part::Row(0), row.to_string()));
        assert_eq!(form(&bench).crooked(), Some(Part::Row(0)), "{row}");
    }
}

#[test]
fn a_machine_is_offered_the_files_beside_the_project_and_one_picked() {
    let mut bench = Bench::open("add-machine", BARE);
    let folder = bench.window.folder().expect("a project is open");
    begin(&mut bench, Line::Machine, "");
    // The files are listed off the thread that draws, and once.
    assert_eq!(
        bench.window.take_want(),
        Some(Want::Machines(folder.clone()))
    );
    let value = Part::Value;
    assert!(offered(&bench, value).is_empty());
    let files = ["arc.machine", "mill.machine"].map(String::from).to_vec();
    bench
        .window
        .filed(Ok(Some(crate::file::Came::Machines(files))));
    assert_eq!(offered(&bench, value), ["arc.machine", "mill.machine"]);
    act(&mut bench, Act::Take(value, "mill.machine".to_string()));
    assert_eq!(form(&bench).typed(value), Some("mill.machine"));
    assert_eq!(bench.window.take_want(), None);

    // One picked is copied beside the project, and is the machine.
    act(&mut bench, Act::Choose);
    assert_eq!(bench.window.take_want(), Some(Want::Machine(folder)));
    bench.window.filed(Ok(Some(crate::file::Came::Machine(
        "bench.machine".to_string(),
    ))));
    assert_eq!(form(&bench).typed(value), Some("bench.machine"));
    assert_eq!(
        offered(&bench, value),
        ["arc.machine", "bench.machine", "mill.machine"]
    );
    assert!(put(&mut bench));
    assert!(bench.disk().contains("machine \"bench.machine\"\n"));
}

/// The names of the fields of the statement being filled in, in the
/// order they stand.
fn names(bench: &Bench) -> Vec<&'static str> {
    form(bench).fields.iter().map(|field| field.name).collect()
}

#[test]
fn what_an_entry_needs_comes_in_under_it_as_it_is_chosen() {
    let mut bench = Bench::open("add-entry", BARE);
    pocket(&mut bench);
    let needs = TAKES
        .iter()
        .find(|t| t.kind == Some("Pocket"))
        .unwrap()
        .needs;
    assert_eq!(names(&bench), needs);
    // A word half typed says nothing yet.
    field(&mut bench, "entry", "hel");
    assert_eq!(names(&bench), needs);
    // A helix needs how steep it goes and how wide it is, and a floor whose
    // pocket comes down a helix states its chords: they come in at once,
    // under the entry, and are needed.
    field(&mut bench, "entry", "helix");
    let at = needs.iter().position(|n| *n == "entry").unwrap() + 1;
    let mut with = needs.to_vec();
    with.splice(at..at, ["ramp", "helix", "chord"]);
    assert_eq!(names(&bench), with);
    for name in ["ramp", "helix", "chord"] {
        assert!(form(&bench).needed(name), "{name} is needed");
        assert!(!form(&bench).droppable(name), "{name} stays");
    }
    // Backspace in a needed field that is empty does not take it away.
    let adding = bench.window.mode.adding().unwrap();
    assert!(adding
        .key(&Key::Named(Named::Backspace), Modifiers::empty())
        .is_none());
    // A ramp needs no helix, and the floor's pocket no chords: what is
    // empty goes, and what is filled in stays.
    field(&mut bench, "ramp", "3");
    field(&mut bench, "entry", "ramp");
    let mut with = needs.to_vec();
    with.insert(at, "ramp");
    assert_eq!(names(&bench), with);
    // A plunge has no place for a ramp: what is typed there stays, quiet,
    // and is no longer needed, so it may be taken away.
    field(&mut bench, "entry", "plunge");
    assert_eq!(names(&bench), with);
    assert!(form(&bench).unplaced("ramp"));
    assert!(form(&bench).droppable("ramp"));
    // Nor is what has no place offered to be brought in.
    assert!(!offered(&bench, Part::More).contains(&"helix".to_string()));
    assert!(offered(&bench, Part::More).contains(&"leave_wall".to_string()));
}

#[test]
fn a_pocket_that_comes_down_a_helix_is_filled_in_and_goes_in_whole() {
    let mut bench = Bench::open("add-helix", &BARE.replace("setup", &format!("{TOOL}setup")));
    pocket(&mut bench);
    field(&mut bench, "tool", "T5");
    field(&mut bench, "entry", "helix");
    // What came in is asked for like what was always needed.
    assert!(!put(&mut bench));
    assert_eq!(refused(&bench).0, Some(Part::Field("ramp")));
    field(&mut bench, "ramp", "3");
    field(&mut bench, "helix", "6");
    field(&mut bench, "chord", "0.01");
    assert!(put(&mut bench));
    assert!(bench.window.mode.adding().is_none(), "it was taken");
    assert!(bench
        .disk()
        .contains("entry=helix, ramp=3, helix=6, chord=0.01"));
}

#[test]
fn a_peck_brings_in_how_far_back_and_a_setups_x_its_z() {
    let mut bench = Bench::open("add-peck", BARE);
    begin(&mut bench, Line::Run, "Drill");
    field(&mut bench, "holes", "Hole");
    act(&mut bench, Act::Bring("peck"));
    assert!(!form(&bench).needed("back"));
    field(&mut bench, "peck", "1");
    let fields = names(&bench);
    let peck = fields.iter().position(|n| *n == "peck").unwrap();
    assert_eq!(fields.get(peck + 1), Some(&"back"));
    assert!(form(&bench).needed("back") && form(&bench).needed("peck"));
    // With no peck, neither is needed, and what is empty of them goes.
    field(&mut bench, "peck", "");
    assert!(!names(&bench).contains(&"back"));
    assert!(!form(&bench).needed("peck"));

    act(&mut bench, Act::Abandon);
    begin(&mut bench, Line::Setup, "");
    act(&mut bench, Act::Bring("x"));
    field(&mut bench, "x", "0 1 0");
    assert_eq!(names(&bench), ["offset", "sits", "x", "z"]);
    assert!(form(&bench).needed("z"));
}

#[test]
fn several_holes_begin_a_drill_with_their_names_and_their_setup_and_write_nothing() {
    let mut window = crate::tests::undrilled_plate();
    let holes = ["H1", "H2", "H3", "H4"].map(|name| crate::tests::named(&window, name));
    window.update(Message::ChooseAll(holes.to_vec()));
    let drill = crate::properties::drill_these(&holes, window.entries()).unwrap();
    window.update(Message::Add(drill));
    let Stage::Filling(form) = &window.mode.adding().unwrap().stage else {
        panic!("holes go straight to the form of a drill");
    };
    assert_eq!(form.takes.kind, Some("Drill"));
    assert_eq!(form.typed(Part::Field("holes")), Some("H1 H2 H3 H4"));
    assert_eq!(form.typed(Part::Field("setup")), Some("Top"));
    assert_eq!(form.typed(Part::Field("tool")), Some(""));
    // The holes stay chosen while the run is filled in, and nothing is
    // written until it is put in.
    assert_eq!(window.every_chosen(), holes);
    assert!(window.take_job().is_none());
}

#[test]
fn several_holes_begin_a_run_of_another_kind_that_goes_down_them_with_their_names() {
    let reamer = "tool T5 Reamer(dia=3.4, flute_len=20)\n";
    let part =
        crate::tests::plate(|text| text.replace("\nsetup Top", &format!("{reamer}\nsetup Top")));
    let mut window = crate::Window::new(crate::Show::Part(part), Default::default());
    let holes = ["H1", "H2"].map(|name| crate::tests::named(&window, name));
    window.update(Message::ChooseAll(holes.to_vec()));
    let runs = crate::properties::runs_these(&holes, window.entries(), window.project());
    let ream = runs.into_iter().find(|(word, _)| word == "+ ream these");
    window.update(Message::Add(ream.expect("a reamer fits both").1));
    let Stage::Filling(form) = &window.mode.adding().unwrap().stage else {
        panic!("holes go straight to the form of the run");
    };
    assert_eq!(form.takes.kind, Some("Ream"));
    assert_eq!(form.typed(Part::Field("holes")), Some("H1 H2"));
    assert_eq!(form.typed(Part::Field("setup")), Some("Top"));
    assert!(window.take_job().is_none());
}

/// A library of the user's own, as the watch would hand it to the window.
struct Shelf {
    dir: std::path::PathBuf,
}

impl Shelf {
    fn of(name: &str, text: &str, bench: &mut Bench) -> Self {
        let dir = std::env::temp_dir().join(format!("bedev-shelf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let place = dir.join("library.txt");
        std::fs::write(&place, text).unwrap();
        let kept = std::sync::Arc::new(Kept::read(&place));
        bench.window.update(Message::Kept(kept));
        Self { dir }
    }
}

impl Drop for Shelf {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

const LIBRARY: &str = "units mm
machine Mill \"mills/vmc.machine\"
tool T5 Endmill(dia=10.0, note=\"3 flute carbide\")
tool T7 Drill(dia=5, point=118, flute_len=30)
preset Rough Pocket(tool=T5, stepover=4, stepdown=2.5, direction=climb, entry=plunge,
                    feed=900, plunge=300, lift=5, spindle=8000, coolant=on)
preset Finish Pocket(tool=Endmill, stepover=1, stepdown=5, direction=climb, entry=plunge,
                     feed=600, plunge=200, lift=5, spindle=9000, coolant=on)
preset Holes Drill(feed=200, lift=5, spindle=1500, coolant=on)
";

fn tooled() -> String {
    BARE.replacen("setup Top", &format!("{TOOL}setup Top"), 1)
}

#[test]
fn the_librarys_tools_are_chosen_and_put_in_under_the_last_tool_with_the_numbers_given() {
    let mut bench = Bench::open("add-kept-tools", &tooled());
    let _shelf = Shelf::of("tools", LIBRARY, &mut bench);
    act(&mut bench, Act::Kept);
    // Nothing chosen, nothing is asked for.
    assert!(!put(&mut bench));
    assert_eq!(
        refused(&bench),
        (None, words::adding::NONE_CHOSEN.to_string())
    );
    // The drill first, then the end mill, which the project has a T5 of.
    act(&mut bench, Act::Pick(1));
    act(&mut bench, Act::Pick(0));
    act(&mut bench, Act::Pick(0));
    act(&mut bench, Act::Pick(0));
    assert!(put(&mut bench));
    let disk = bench.disk();
    let tools = "tool T5 Endmill(dia=10.0)\n\
                 tool T7 Drill(dia=5, point=118, flute_len=30)\n\
                 tool T1 Endmill(dia=10.0)\n";
    assert!(disk.contains(tools), "{disk}");
    // The note is the library's, and the project is never given it.
    assert!(!disk.contains("carbide"));
    assert!(bench.window.mode.adding().is_none());
}

#[test]
fn a_preset_fills_in_the_runs_fields_to_be_seen_and_changed_before_it_goes_in() {
    let mut bench = Bench::open("add-preset", &tooled());
    let _shelf = Shelf::of("preset", LIBRARY, &mut bench);
    begin(&mut bench, Line::Run, "Pocket");
    let library = bench.window.library().unwrap().clone();
    let project = bench.window.project().cloned();
    // Until the tool is named, every preset for a pocket fits.
    let (tool, fit) = fits(form(&bench), "Pocket", Some(&library), project.as_ref());
    assert_eq!((tool, fit), (None, vec![0, 1]));
    field(&mut bench, "tool", "T5");
    // The project's T5 is the library's T5, so both fit it.
    let (tool, fit) = fits(form(&bench), "Pocket", Some(&library), project.as_ref());
    assert_eq!((tool, fit), (Some("T5"), vec![0, 1]));
    act(&mut bench, Act::Preset(0));
    let typed = |bench: &Bench, name| form(bench).typed(Part::Field(name)).map(str::to_string);
    assert_eq!(typed(&bench, "stepover").as_deref(), Some("4"));
    assert_eq!(typed(&bench, "spindle").as_deref(), Some("8000"));
    // What the project says is not the preset's to fill in.
    assert_eq!(typed(&bench, "floor").as_deref(), Some(""));
    // Another preset is typed over the first, and a value over that.
    act(&mut bench, Act::Preset(1));
    assert_eq!(typed(&bench, "stepover").as_deref(), Some("1"));
    field(&mut bench, "stepover", "1.5");
    field(&mut bench, "setup", "Top");
    field(&mut bench, "floor", "Floor");
    assert!(put(&mut bench));
    let disk = bench.disk();
    assert!(
        disk.contains("stepover=1.5") && disk.contains("spindle=9000"),
        "{disk}"
    );
}

#[test]
fn a_preset_of_a_library_in_another_unit_fills_in_nothing_and_says_why() {
    let mut bench = Bench::open("add-preset-inch", &tooled());
    let inch = LIBRARY.replacen("units mm", "units inch", 1);
    let _shelf = Shelf::of("inch", &inch, &mut bench);
    begin(&mut bench, Line::Run, "Pocket");
    act(&mut bench, Act::Preset(0));
    let typed = form(&bench).typed(Part::Field("stepover"));
    assert!(typed.is_none_or(str::is_empty));
    let (at, why) = refused(&bench);
    assert_eq!(at, None);
    assert_eq!(why, "the library is written in inch and the project in mm");
}

#[test]
fn the_librarys_machine_is_put_in_written_from_the_projects_folder() {
    let mut bench = Bench::open("add-kept-machine", BARE);
    let shelf = Shelf::of("machine", LIBRARY, &mut bench);
    begin(&mut bench, Line::Machine, "");
    act(&mut bench, Act::Machine(0));
    assert!(bench.work());
    let disk = bench.disk();
    let line = disk
        .lines()
        .find(|line| line.starts_with("machine "))
        .unwrap();
    assert!(line.ends_with("mills/vmc.machine\""), "{line}");
    // Nothing of the library but its file's place is copied in.
    assert!(!disk.contains("Mill"));
    // It names the library's machine's file from where the project is.
    let kept = shelf.dir.join("mills").join("vmc.machine");
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(&kept, "").unwrap();
    let file = line.trim_start_matches("machine \"").trim_end_matches('"');
    let found = bench.window.folder().unwrap().join(file);
    let same = |path: &std::path::Path| std::fs::canonicalize(path).unwrap();
    assert_eq!(same(&found), same(&kept));
}

#[test]
fn a_run_is_not_put_in_a_setup_that_does_not_reach_what_it_is_pointed_at() {
    use crate::facts::tests::UNDERSIDE;
    let mut bench = Bench::on_mill("add-unreaching", UNDERSIDE);
    begin(&mut bench, Line::Run, "Face");
    for (name, typed) in [
        ("setup", "Top"),
        ("tool", "T1"),
        ("on", "Belly"),
        ("stepover", "6.0"),
        ("stepdown", "5"),
        ("feed", "800"),
        ("plunge", "300"),
        ("lift", "5"),
        ("spindle", "3000"),
        ("coolant", "on"),
    ] {
        field(&mut bench, name, typed);
    }
    act(&mut bench, Act::Put);
    // The core refuses the text before it is written, in its own words.
    assert!(bench.work());
    assert_eq!(bench.disk(), UNDERSIDE);
    assert_eq!(
        refused(&bench),
        (
            Some(Part::Field("setup")),
            "run Face Belly: setup `Top` does not reach `Belly`: the machine cannot hold the tool along its axis there".to_string()
        )
    );
    // In the setup that reaches it is written.
    field(&mut bench, "setup", "Under");
    act(&mut bench, Act::Put);
    assert!(bench.work());
    assert!(bench.disk().contains("setup=Under, tool=T1, on=Belly"));
}

/// A plate with four holes 3.4 mm across and one 6 mm, and a drill of
/// each diameter.
pub(crate) const DRILLED: &str = include_str!("../../../bedev-oracle/cases/drilled_plate.part");

#[test]
fn a_run_is_offered_only_the_tools_it_may_take_for_what_it_is_pointed_at() {
    let project = Project::read(DRILLED).unwrap();
    let entries = crate::outline::unplanned(&project);
    let drill = takes(Line::Run, "Drill");
    let holds = drill.holds("tool").unwrap();
    let offered = |holes: Option<&str>| {
        let offers = offers_for(drill, "tool", holds, &entries, &[]);
        let says = |field: &str| holes.filter(|_| field == "holes").map(str::to_string);
        let (offers, fit) = fitting_offers(drill, holds, offers, Some(&project), &says);
        let names: Vec<String> = offers.into_iter().map(|offer| offer.text).collect();
        (names, fit)
    };
    let names = |names: &[&str]| -> Vec<String> { names.iter().map(|n| n.to_string()).collect() };
    // The 6 mm drill is not offered for the 3.4 mm holes, nor the other
    // for the 6 mm one.
    assert_eq!(offered(Some("H1 H2")), (names(&["T3"]), Some(None)));
    assert_eq!(offered(Some("Middle")), (names(&["T4"]), Some(None)));
    // Pointed at nothing yet, or at what is not there, every drill is.
    assert_eq!(offered(None), (names(&["T3", "T4"]), None));
    assert_eq!(offered(Some("Nowhere")), (names(&["T3", "T4"]), None));
    // Holes no one drill makes are offered none, and why the first may
    // not be taken is the core's to say.
    let (none, why) = offered(Some("H1 Middle"));
    assert!(none.is_empty());
    let why = why.flatten().expect("why");
    let core = project.tool_fits("Drill", &[0, 4], &project.tools[0]);
    assert_eq!(why, core.unwrap_err().to_string());
    assert!(
        why.starts_with("`Middle` is 6 mm across and `T3` is 3.4 mm"),
        "{why}"
    );
    // A field that names no tool is offered what it was.
    let setup = drill.holds("setup").unwrap();
    let offers = offers_for(drill, "setup", setup, &entries, &[]);
    let says = |_: &str| Some("H1".to_string());
    let kept = fitting_offers(drill, setup, offers.clone(), Some(&project), &says);
    assert_eq!(kept, (offers, None));
}

#[test]
fn the_form_offers_a_run_the_tools_it_may_take() {
    let mut bench = Bench::open("add-fitting", DRILLED);
    begin(&mut bench, Line::Run, "Drill");
    field(&mut bench, "holes", "H1 H2");
    assert_eq!(offered(&bench, Part::Field("tool")), ["T3"]);
    field(&mut bench, "holes", "Middle");
    assert_eq!(offered(&bench, Part::Field("tool")), ["T4"]);
}

#[test]
fn the_librarys_tools_say_why_the_run_they_are_asked_for_may_not_take_them() {
    let library = "units mm
tool T1 Drill(dia=3.4, point=118, flute_len=39)
tool T2 Drill(dia=6.0, point=118, flute_len=28)
tool T5 Endmill(dia=10.0)
";
    let mut bench = Bench::open("add-kept-unfit", DRILLED);
    let _shelf = Shelf::of("unfit", library, &mut bench);
    let unfit = |bench: &Bench| match &bench.window.mode.adding().unwrap().stage {
        Stage::Kept(taking) => taking.unfit.clone(),
        _ => panic!("the library's tools are chosen from"),
    };
    // Asked for with the run that drills the 3.4 mm holes chosen, the
    // drill of that diameter fits and the others say why not, each under
    // the name the project would give it.
    let run = crate::outline::nth(bench.window.entries(), Line::Run, 0).unwrap();
    bench.window.update(Message::Choose(run));
    act(&mut bench, Act::Kept);
    let said = unfit(&bench);
    assert_eq!(said.len(), 3);
    assert_eq!(said[0], None);
    let wide = said[1].as_deref().expect("why");
    assert!(wide.contains("`T2` is 6 mm: a drill makes"), "{wide}");
    assert!(wide.starts_with("run stage 1: `H1` is "), "{wide}");
    let project = bench.window.project().unwrap();
    let mut mill = bench.window.library().unwrap().tools[2].tool.clone();
    mill.name = "T5".to_string();
    let core = project
        .tool_fits("Drill", &[0, 1, 2, 3], &mill)
        .unwrap_err();
    assert_eq!(said[2], Some(format!("run stage 1: {core}")));
    // One that does not fit may be put in all the same.
    act(&mut bench, Act::Pick(1));
    assert!(put(&mut bench));
    assert!(bench.disk().contains("tool T2 Drill(dia=6.0"));

    // With no run chosen, nothing is said of any.
    let mut bench = Bench::open("add-kept-any", DRILLED);
    let _shelf = Shelf::of("any", library, &mut bench);
    bench.window.update(Message::ClearChoice);
    act(&mut bench, Act::Kept);
    assert!(unfit(&bench).iter().all(Option::is_none));
}

/// The part with a face on its underside, with one setup, which does
/// not reach it, and no run pointed at it.
fn underside() -> String {
    let text = crate::facts::tests::UNDERSIDE;
    let text = text.replace(
        "setup Under(offset=G55, sits=0 0 0, x=1 0 0, z=0 0 -1)\n",
        "",
    );
    let (kept, _) = text
        .split_once("run Face(setup=Top, tool=T1, on=Belly")
        .unwrap();
    kept.to_string()
}

#[test]
fn a_setup_is_made_from_the_face_that_should_face_up() {
    let mut bench = Bench::on_mill("facing", &underside());
    let named = |bench: &Bench, name: &str| {
        let entries = bench.window.entries();
        let named = |e: &Entry| e.placed.name.as_deref() == Some(name);
        entries.iter().position(named).unwrap()
    };
    let (belly, deck) = (named(&bench, "Belly"), named(&bench, "Deck"));
    assert!(bench.window.entries()[belly].told.unreached());
    // Asked for, a face is pressed: nothing is put in yet, and the
    // strip that offers runs stands aside.
    bench.window.update(Message::Facing(true));
    assert!(bench.window.mode.facing() && bench.window.mode.adding().is_none());
    assert!(bench.window.facing_banner().is_some());
    bench.window.update(Message::Choose(deck));
    assert_eq!(bench.window.face(), Some(deck));
    // Each face pressed is looked down on, as the spindle will.
    let down = |axis: [f32; 3]| crate::views::Aim::along(axis).unwrap();
    assert_eq!(bench.window.target_aim(), down([0.0, 0.0, 1.0]));
    bench.window.update(Message::Choose(belly));
    assert_eq!(bench.window.face(), Some(belly));
    assert_eq!(bench.window.target_aim(), down([0.0, 0.0, -1.0]));
    assert!(bench.window.actions().is_none());
    // What is no face is none, and Escape asks no longer.
    bench.window.update(Message::Choose(named(&bench, "Top")));
    assert_eq!(bench.window.face(), None);
    let escape = iced::keyboard::Key::Named(Named::Escape);
    let key = bench.window.key(&escape, Modifiers::empty(), false);
    assert!(matches!(key, Some(Message::Facing(false))));

    // Taken, the form that puts a setup in opens with the directions
    // that hold the face up, and nothing is written.
    bench.window.update(Message::Choose(belly));
    act(&mut bench, Act::SetupFacing(belly));
    assert!(!bench.window.mode.facing());
    let filled = form(&bench);
    assert_eq!(filled.takes.line, Line::Setup);
    assert_eq!(filled.typed(Part::Field("x")), Some("1 0 0"));
    assert_eq!(filled.typed(Part::Field("z")), Some("0 0 -1"));
    assert_eq!(filled.typed(Part::Field("offset")), Some(""));
    assert_eq!(bench.disk(), underside());
    // The rest is filled in there, and the form writes it as it writes
    // any statement: the setup then reaches the face.
    field(&mut bench, "offset", "G55");
    field(&mut bench, "sits", "0 0 0");
    assert!(put(&mut bench));
    let disk = bench.disk();
    assert!(
        disk.contains("(offset=G55, sits=0 0 0, x=1 0 0, z=0 0 -1)"),
        "{disk}"
    );
    let entries = crate::facts::tests::told_on_mill(&disk);
    let belly = entries
        .iter()
        .find(|e| e.placed.name.as_deref() == Some("Belly"))
        .unwrap();
    assert_eq!(belly.told.setup(), Some(Some(1)));

    // What is no face begins nothing.
    bench.reload();
    let top = named(&bench, "Top");
    act(&mut bench, Act::SetupFacing(top));
    assert!(bench.window.mode.adding().is_none());
}

#[test]
fn a_machine_put_in_from_a_proposal_that_lacked_one_brings_the_proposal_back() {
    use crate::proposing::{Act as Asks, Cannot, State};
    let mut bench = Bench::open("add-for-proposal", BARE);
    let asks = Asks::Ask(bedev_project::Scope::Project);
    bench.window.update(Message::Propose(asks));
    assert_eq!(bench.window.cannot(), Some(Cannot::NoMachine));
    // The form the proposal offers is all that is on while it is filled
    // in.
    act(&mut bench, Act::Open);
    assert!(bench.window.mode.proposing().is_none());
    let whole = Part::Whole;
    act(
        &mut bench,
        Act::Typed(whole, "machine \"mill.machine\"".to_string()),
    );
    act(&mut bench, Act::Enter(whole));
    assert!(bench.work());
    assert!(bench.disk().contains("machine \"mill.machine\""));
    // Written, the form is gone and the proposal is back, to be asked
    // for again once the machine is read.
    assert!(bench.window.mode.adding().is_none());
    let back = bench.window.mode.proposing().expect("it is back");
    assert!(matches!(back.state, State::Cannot));
}
