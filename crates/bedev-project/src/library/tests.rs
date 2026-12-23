use super::*;
use crate::{insert_after, Project};

/// A library with something of everything it may hold.
const KEPT: &str = "\
# The tools on the shelf.
units mm
machine Mill \"mills/vmc.machine\"
tool T5 Endmill(dia=10, flute_len=22, stickout=40, note=\"3 flute carbide\")
tool T7 Drill(dia=5, point=118, flute_len=30)

preset Rough Pocket(material=\"6061\", tool=T5, stepover=4, stepdown=2.5,
                    direction=climb, entry=ramp, ramp=3, feed=800, plunge=300,
                    lift=5, spindle=8000, coolant=on)
preset Holes Drill(tool=Drill, feed=200, lift=5, spindle=1500, coolant=on, peck=2, back=0.5)
preset Walls Side(tool=Endmill, stepdown=5, direction=climb, feed=600, plunge=200,
                  lift=5, spindle=8000, coolant=on)
";

/// A project with one tool, a floor and a hole to cut.
const PROJECT: &str = "\
units mm
stock Box(w=100, l=100, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=6)
setup Top(offset=G54, sits=0 0 0)
frame Deep(origin=0 0 -5, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deep, 20 20, 80 20, 80 80, 20 80)
surface Floor Region(loop=Rim)
";

fn kept() -> Library {
    Library::read(KEPT).expect("the library reads")
}

/// The first thing wrong with a library's text: what refuses it whole,
/// or why the first statement left out of it was.
fn wrong(text: &str) -> LibraryError {
    match Library::read(text) {
        Err(e) => e,
        Ok(library) => library.unread.first().expect("a line is wrong").clone(),
    }
}

fn fault(text: &str) -> (usize, LibraryFault) {
    let e = wrong(text);
    (e.line, e.fault)
}

#[test]
fn a_library_reads_what_it_holds_and_keeps_its_text_byte_for_byte() {
    let library = kept();
    assert_eq!(library.text(), KEPT);
    assert_eq!(library.units, Unit::Mm);
    assert_eq!(library.machines.len(), 1);
    assert_eq!(library.machines[0].name, "Mill");
    assert_eq!(library.machines[0].file, "mills/vmc.machine");
    let names: Vec<&str> = library.tools.iter().map(|t| t.tool.name.as_str()).collect();
    assert_eq!(names, ["T5", "T7"]);
    let t5 = &library.tools[0];
    assert_eq!((t5.kind.as_str(), t5.line), ("Endmill", 4));
    assert_eq!(t5.note.as_deref(), Some("3 flute carbide"));
    assert_eq!(
        t5.fields,
        [("dia", "10"), ("flute_len", "22"), ("stickout", "40")]
            .map(|(n, v)| (n.to_string(), v.to_string()))
    );
    let rough = &library.presets[0];
    assert_eq!(
        (rough.name.as_str(), rough.run, rough.line),
        ("Rough", "Pocket", 7)
    );
    assert_eq!(rough.material.as_deref(), Some("6061"));
    assert_eq!(rough.tool, Some(PresetTool::Named("T5".to_string())));
    assert_eq!(rough.fields[0], ("stepover", "4".to_string()));
    assert_eq!(rough.fields.len(), 10);
    assert_eq!(library.presets[1].tool, Some(PresetTool::Kind("Drill")));
    assert_eq!(library.presets[2].material, None);
}

#[test]
fn a_library_tool_is_read_by_the_reader_that_reads_a_project_tool() {
    let line = "tool T5 Endmill(dia=10, flute_len=22, corner_radius=1)";
    for units in [Unit::Mm, Unit::Inch] {
        let head = format!("units {}\n", units.word());
        let library = Library::read(&format!("{head}{line}\n")).expect("reads");
        let project = Project::read(&format!(
            "{head}stock Box(w=1, l=1, h=1, x=0, y=0, z=0)\n{line}\n"
        ))
        .expect("reads");
        assert_eq!(library.tools[0].tool, project.tools[0]);
    }
    // What a project refuses in a tool, a library refuses alike.
    for bad in [
        "tool T5 Endmill(dia=-1)",
        "tool T5 Endmill(dai=10)",
        "tool T5 Endmill(dia=10, angle=90)",
        "tool X5 Endmill(dia=10)",
        "tool T5 Endmil(dia=10)",
        "tool T5 FormTool(dia=10)",
    ] {
        let project = Project::read(&format!(
            "units mm\nstock Box(w=1, l=1, h=1, x=0, y=0, z=0)\n{bad}\n"
        ))
        .expect_err("refused");
        let (line, fault) = fault(&format!("units mm\n\n{bad}\n"));
        assert_eq!(
            (line, fault),
            (3, LibraryFault::Read(project.fault)),
            "{bad}"
        );
    }
}

#[test]
fn a_preset_holds_only_what_its_kind_of_run_takes() {
    let head = "units mm\ntool T7 Drill(dia=5, point=118, flute_len=30)\n";
    let refused = |preset: &str| fault(&format!("{head}{preset}\n"));
    let read = |fault| LibraryFault::Read(fault);
    assert_eq!(
        refused("preset P Pocket(floor=Floor)"),
        (3, read(Fault::Field("floor".to_string())))
    );
    assert_eq!(
        refused("preset P Pocket(setup=Top)"),
        (3, read(Fault::Field("setup".to_string())))
    );
    assert_eq!(
        refused("preset P Pocket(peck=2)"),
        (3, read(Fault::Field("peck".to_string())))
    );
    assert_eq!(
        refused("preset P Pocket(feed=800,\n  direction=up)"),
        (4, read(Fault::Value("direction")))
    );
    assert_eq!(
        refused("preset P Face(feed=fast)"),
        (3, read(Fault::Value("feed")))
    );
    assert_eq!(
        refused("preset P Face(material=6061)"),
        (3, read(Fault::Value("material")))
    );
    assert!(matches!(
        refused("preset P Slot(feed=1)"),
        (3, LibraryFault::Read(Fault::Kind { .. }))
    ));
    assert!(matches!(
        refused("preset P Face(tool=T9)"),
        (3, LibraryFault::Read(Fault::NoSuch { .. }))
    ));
    assert_eq!(
        refused("preset P Drill(tool=Endmill)"),
        (
            3,
            LibraryFault::NotFor {
                tool: "Endmill".to_string(),
                run: "Drill"
            }
        )
    );
    assert_eq!(
        refused("preset P Face(feed=1, 2 3)"),
        (3, read(Fault::Row("2 3".to_string())))
    );
    assert_eq!(
        refused("preset P Face(feed=1)\npreset P Side(feed=1)"),
        (4, read(Fault::Named("P".to_string())))
    );
    assert_eq!(
        refused("preset P(x) Face(feed=1)"),
        (3, read(Fault::Bracket))
    );
    assert!(Library::read(&format!("{head}preset P Drill(tool=T7, depth=4)\n")).is_ok());
}

#[test]
fn a_line_that_is_wrong_is_said_with_its_line() {
    assert_eq!(
        fault("machine Mill \"m.machine\""),
        (1, LibraryFault::Lacks)
    );
    assert_eq!(
        fault("units mm\nrun Face(feed=1)"),
        (2, LibraryFault::Line("run".to_string()))
    );
    assert_eq!(
        fault("units mm\nunits inch"),
        (2, LibraryFault::Read(Fault::Twice("units".to_string())))
    );
    assert_eq!(
        fault("units mm\nmachine Mill m.machine"),
        (
            2,
            LibraryFault::Read(Fault::Written("machine Name \"file\""))
        )
    );
    assert_eq!(
        fault("units mm\nmachine Mill \"a\"\nmachine Mill \"b\""),
        (3, LibraryFault::Read(Fault::Named("Mill".to_string())))
    );
    assert_eq!(
        fault("units mm\nmachine Mi*ll \"a\""),
        (2, LibraryFault::Name("Mi*ll".to_string()))
    );
    assert_eq!(
        fault("units mm\ntool T1 Endmill(dia=1)\ntool T1 Endmill(dia=2)"),
        (3, LibraryFault::Read(Fault::Named("T1".to_string())))
    );
    assert_eq!(
        fault("units mm\ntool T1 Endmill(dia=1, note=carbide)"),
        (2, LibraryFault::Read(Fault::Value("note")))
    );
    let e = wrong("units mm\nrun Face(feed=1)");
    assert_eq!(
        e.to_string(),
        "line 2: no line of a library begins with `run`"
    );
    let e = wrong("units mm\ntool T1 Endmill(dia=1, dai=2)");
    assert_eq!(e.to_string(), "line 2: there is no `dai` here");
}

#[test]
fn what_is_added_stands_after_its_kind_and_the_rest_stays_byte_for_byte() {
    let library = kept();
    let added = library
        .add_tool(
            "T9",
            "Ballmill",
            &[("dia", "6"), ("flute_len", "12")],
            Some("long reach"),
        )
        .expect("added");
    let line = "tool T9 Ballmill(dia=6, flute_len=12, note=\"long reach\")\n";
    assert_eq!(added.replacen(line, "", 1), KEPT);
    let read = Library::read(&added).expect("reads");
    assert_eq!(read.tools[2].line, 6);
    assert_eq!(read.tools[2].note.as_deref(), Some("long reach"));
    assert_eq!(read.text(), added);

    let added = library
        .add_machine("Lathe", "C:/m/lathe.machine")
        .expect("added");
    let line = "machine Lathe \"C:/m/lathe.machine\"\n";
    assert_eq!(added.replacen(line, "", 1), KEPT);
    assert_eq!(Library::read(&added).expect("reads").machines[1].line, 4);

    let fields = [("stepover", "1"), ("stepdown", "1"), ("feed", "300")];
    let added = library
        .add_preset("Finish", "Face", Some("6061"), Some("T5"), &fields)
        .expect("added");
    let line = "preset Finish Face(material=\"6061\", tool=T5, stepover=1, stepdown=1, feed=300)\n";
    assert!(added.ends_with(line));
    assert_eq!(added.replacen(line, "", 1), KEPT);

    // Into a library with none of its kind, at the end; with the text's
    // own line ends, and one put after a last line that has none.
    let bare = Library::read("units inch\r\n# kept\r\n").expect("reads");
    let added = bare.add_machine("Mill", "vmc.machine").expect("added");
    assert_eq!(
        added,
        "units inch\r\n# kept\r\nmachine Mill \"vmc.machine\"\r\n"
    );
    let bare = Library::read("units mm").expect("reads");
    let added = bare.add_machine("Mill", "vmc.machine").expect("added");
    assert_eq!(added, "units mm\nmachine Mill \"vmc.machine\"\n");
}

#[test]
fn a_new_library_is_written_in_the_unit_it_is_made_for() {
    for units in [Unit::Mm, Unit::Inch] {
        let empty = Library::empty(units);
        assert_eq!(empty.units, units);
        assert_eq!(empty.text(), format!("version 1\nunits {}\n", units.word()));
        // It is what reading its text gives.
        assert_eq!(Library::read(empty.text()).expect("reads"), empty);
        // So a project in that unit is given what is put into it.
        let project = Project::read(&PROJECT.replacen("mm", units.word(), 1)).expect("reads");
        let added = empty
            .add_tool("T1", "Endmill", &[("dia", "0.25")], None)
            .expect("added");
        assert_eq!(
            added,
            format!(
                "version 1\nunits {}\ntool T1 Endmill(dia=0.25)\n",
                units.word()
            )
        );
        let library = Library::read(&added).expect("reads");
        assert!(library.tool_text(&library.tools[0], &project).is_ok());
    }
}

/// A library with three lines that do not read among those that do.
const PARTLY: &str = "\
units mm
tool T5 Endmill(dia=10, flute_len=22)
tool T6 Endmill(dia=6, dai=2)
preset Rough Pocket(tool=T5, stepover=4, feed=800)
preset Odd Pocket(tool=T5, stepover=4, feed=fast,
                  plunge=300)
shelf Top
preset Six Pocket(tool=T6, feed=500)
preset Holes Drill(tool=Drill, feed=200
preset Walls Side(tool=Endmill, feed=600)
machine Mill \"vmc.machine\"
";

#[test]
fn a_line_that_does_not_read_is_left_out_and_the_rest_is_read() {
    let library = Library::read(PARTLY).expect("the rest reads");
    assert_eq!(library.text(), PARTLY);
    let tools: Vec<&str> = library.tools.iter().map(|t| t.tool.name.as_str()).collect();
    assert_eq!(tools, ["T5"]);
    let presets: Vec<&str> = library.presets.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(presets, ["Rough", "Walls"]);
    assert_eq!(library.machines.len(), 1);
    // Each line left out is said with its line, from the first: a tool,
    // a preset, a line that begins no line of a library, a preset for
    // the tool left out, and a bracket left open.
    let said: Vec<String> = library.unread.iter().map(|e| e.to_string()).collect();
    assert_eq!(
        said,
        [
            "line 3: there is no `dai` here",
            "line 5: the value of `feed` is not what it holds",
            "line 7: no line of a library begins with `shelf`",
            "line 8: no tool or kind of tool named `T6` is declared",
            "line 9: the bracket that opens here is not closed before line 10 opens another",
        ]
    );
    // A project is given what was read as from any library.
    let project = Project::read(PROJECT).expect("reads");
    assert!(library.tool_text(&library.tools[0], &project).is_ok());
}

#[test]
fn a_library_with_lines_left_out_is_added_to_and_keeps_them() {
    let library = Library::read(PARTLY).expect("the rest reads");
    let added = library
        .add_tool("T6", "Endmill", &[("dia", "6")], None)
        .expect("added");
    let line = "tool T6 Endmill(dia=6)\n";
    assert_eq!(added.replacen(line, "", 1), PARTLY);
    // The tool stands after the last that reads, and the preset for it
    // reads now.
    let read = Library::read(&added).expect("reads");
    assert_eq!(read.tools[1].line, 3);
    assert_eq!(read.unread.len(), library.unread.len() - 1);
    assert!(read.presets.iter().any(|p| p.name == "Six"));
    // What would be one more line left out is not put in.
    let e = library
        .add_tool("T5", "Endmill", &[("dia", "3")], None)
        .expect_err("refused");
    assert_eq!(
        (e.line, e.fault),
        (3, LibraryFault::Read(Fault::Named("T5".to_string())))
    );
    let e = library
        .add_preset("Rough", "Face", None, None, &[("feed", "1")])
        .expect_err("refused");
    assert_eq!(
        e.fault,
        LibraryFault::Read(Fault::Named("Rough".to_string()))
    );
}

#[test]
fn a_library_is_refused_whole_only_where_no_length_in_it_is_known() {
    let refused = |text: &str| {
        let e = Library::read(text).expect_err("refused");
        (e.line, e.fault)
    };
    assert_eq!(
        refused("tool T5 Endmill(dia=10)\n"),
        (1, LibraryFault::Lacks)
    );
    assert_eq!(
        refused("units furlong\ntool T5 Endmill(dia=10)\n"),
        (
            1,
            LibraryFault::Read(Fault::Written("units mm or units inch"))
        )
    );
    assert_eq!(
        refused("units mm\nunits inch\n"),
        (2, LibraryFault::Read(Fault::Twice("units".to_string())))
    );
    let newer = Fault::Newer {
        version: "2".to_string(),
        newest: 1,
    };
    assert_eq!(
        refused("version 2\nunits mm\nshelf Top(\n"),
        (1, LibraryFault::Read(newer))
    );
    assert_eq!(
        refused("version two\nunits mm\n"),
        (1, LibraryFault::Read(Fault::Written("version 1")))
    );
    assert_eq!(
        refused("version 1\nunits mm\nversion 1\n"),
        (3, LibraryFault::Read(Fault::Twice("version".to_string())))
    );
}

#[test]
fn a_library_with_its_version_says_what_it_says_without() {
    let with = Library::read(&format!("version 1\n{KEPT}")).expect("reads");
    let without = kept();
    assert_eq!(with.tools.len(), without.tools.len());
    assert_eq!(with.presets.len(), without.presets.len());
    assert_eq!(with.tools[0].tool, without.tools[0].tool);
    assert_eq!(with.tools[0].line, without.tools[0].line + 1);
    assert!(with.unread.is_empty());
    // What is added keeps the line, and puts none into a text without.
    let added = with.add_machine("Lathe", "l.machine").expect("added");
    assert!(added.starts_with("version 1\n# The tools"), "{added}");
    let added = without.add_machine("Lathe", "l.machine").expect("added");
    assert!(added.starts_with("# The tools"), "{added}");
    assert!(!added.contains("version"));
}

#[test]
fn what_a_preset_once_left_as_leave_is_read_as_its_kind_of_run_reads_it() {
    let old = "\
units mm
preset Facing Face(stepover=6, leave=0.1)
preset Clearing Pocket(stepover=3, leave = 0.2, feed=800)  # kept
preset Rough Side(stepdown=4, leave=0.3)
";
    let new = "\
units mm
preset Facing Face(stepover=6, leave_floor=0.1)
preset Clearing Pocket(stepover=3, leave_floor = 0.2, leave_wall=0.2, feed=800)  # kept
preset Rough Side(stepdown=4, leave=0.3)
";
    let (read, now) = (
        Library::read(old).expect("reads"),
        Library::read(new).expect("reads"),
    );
    assert!(read.unread.is_empty(), "{:?}", read.unread);
    assert_eq!(read.presets, now.presets);
    let fields = |at: usize| -> Vec<&str> {
        let fields = read.presets[at].fields.iter().map(|(f, _)| *f);
        fields.filter(|f| f.starts_with("leave")).collect()
    };
    // A face's on its plane, a pocket's on its floor and its walls
    // both, and a pass round walls names none: what it leaves on them
    // is said as it was.
    assert_eq!(fields(0), ["leave_floor"]);
    assert_eq!(fields(1), ["leave_floor", "leave_wall"]);
    assert_eq!(fields(2), ["leave"]);
    // Added to, its text holds the new words and is else what it was.
    let added = read.add_machine("Mill", "vmc.machine").expect("added");
    assert_eq!(
        added,
        now.add_machine("Mill", "vmc.machine").expect("added")
    );
    assert!(added.starts_with(new), "{added}");
}

#[test]
fn a_librarys_old_words_are_read_as_new_and_written_new_when_it_is_added_to() {
    // Its own, a line word and a field, and a project's: a tool's line
    // word, kind word and field, and a field of a `Face` run.
    let old = "\
units mm
was_tool T5 WasEndmill(was_dia=10, flute_len=22)  # kept
was_preset Rough Face(was_material=\"6061\", tool=T5, stepover=4, was_feed=800)
preset Deep Pocket(tool=T5, stepover=4)
";
    let new = "\
units mm
tool T5 Endmill(dia=10, flute_len=22)  # kept
preset Rough Face(material=\"6061\", tool=T5, stepover=4, feed=800)
preset Deep Pocket(tool=T5, stepover=4)
";
    let (read, now) = (
        Library::read(old).expect("reads"),
        Library::read(new).expect("reads"),
    );
    assert!(read.unread.is_empty(), "{:?}", read.unread);
    assert_eq!(read.text(), old);
    assert_eq!(read.tools, now.tools);
    assert_eq!(read.presets, now.presets);
    assert_eq!(read.presets[0].material.as_deref(), Some("6061"));
    assert_eq!(read.presets[0].fields[1], ("feed", "800".to_string()));
    // Added to, its text holds the new words and is else what it was.
    let added = read.add_machine("Mill", "vmc.machine").expect("added");
    assert_eq!(
        added,
        now.add_machine("Mill", "vmc.machine").expect("added")
    );
    // A field old for one kind of run is no field of another's preset:
    // it is left out, and the rest is read.
    let other = Library::read(&new.replacen("stepover=4)", "was_feed=4)", 1)).expect("reads");
    assert_eq!(other.presets.len(), 1);
    assert_eq!(
        other.unread[0].fault,
        LibraryFault::Read(Fault::Field("was_feed".to_string()))
    );
}

#[test]
fn what_would_not_read_is_not_added() {
    let library = kept();
    let e = library
        .add_tool("T5", "Endmill", &[("dia", "3")], None)
        .expect_err("refused");
    assert_eq!(e.fault, LibraryFault::Read(Fault::Named("T5".to_string())));
    let e = library
        .add_tool("T6", "Endmill", &[("dia", "3, flute_len=9")], None)
        .expect_err("refused");
    assert_eq!(
        e.fault,
        LibraryFault::NotOneValue("dia=3, flute_len=9".to_string())
    );
    let e = library
        .add_preset("Odd", "Pocket", None, None, &[("floor", "Floor")])
        .expect_err("refused");
    assert_eq!(
        e.fault,
        LibraryFault::Read(Fault::Field("floor".to_string()))
    );
    let e = library.add_machine("Mill2", "a\"b").expect_err("refused");
    assert_eq!(e.line, 4);
}

#[test]
fn a_preset_may_give_every_field_of_its_run_that_names_nothing() {
    let pocket = Preset::may("Pocket").expect("a kind of run");
    assert_eq!(
        pocket,
        [
            "stepover",
            "stepdown",
            "direction",
            "entry",
            "feed",
            "plunge",
            "lift",
            "spindle",
            "coolant",
            "ramp",
            "helix",
            "chord",
            "leave_floor",
            "leave_wall"
        ]
    );
    let drill = Preset::may("Drill").expect("a kind of run");
    assert_eq!(
        drill,
        ["depth", "feed", "lift", "spindle", "coolant", "peck", "back"]
    );
    for takes in TAKES.iter().filter(|t| t.line == Line::Run) {
        let may = Preset::may(takes.kind.expect("a kind")).expect("a kind of run");
        for field in takes.needs.iter().chain(takes.may) {
            let names = matches!(takes.holds(field), Some(Holds::Names(_)));
            assert_eq!(may.contains(field), !names, "{field}");
        }
    }
    assert_eq!(Preset::may("Slot"), None);
    assert_eq!(Preset::may("Region"), None);
}

#[test]
fn a_tool_is_given_its_own_number_where_it_is_free() {
    let library = kept();
    let project = Project::read(PROJECT).expect("reads");
    let t5 = library
        .tool_text(&library.tools[0], &project)
        .expect("same units");
    assert_eq!(t5, "tool T5 Endmill(dia=10, flute_len=22, stickout=40)");
    let text = insert_after(PROJECT, 2, &t5).expect("reads");
    let project = Project::read(&text).expect("reads");
    assert_eq!(project.tools[1], library.tools[0].tool);
    // T5 is taken now, and T2 is the first number free.
    let again = library
        .tool_text(&library.tools[0], &project)
        .expect("same units");
    assert_eq!(again, "tool T2 Endmill(dia=10, flute_len=22, stickout=40)");
    let text = insert_after(&text, 3, &again).expect("reads");
    let project = Project::read(&text).expect("reads");
    assert_eq!(project.tools[2].tool, library.tools[0].tool.tool);

    let inch = Project::read(&PROJECT.replace("units mm", "units inch")).expect("reads");
    assert_eq!(
        library.tool_text(&library.tools[0], &inch),
        Err(UnitsDiffer {
            library: Unit::Mm,
            project: Unit::Inch
        })
    );
}

#[test]
fn a_preset_gives_a_run_the_fields_it_holds() {
    let library = kept();
    let project = Project::read(PROJECT).expect("reads");
    let rough = &library.presets[0];
    let fields = library.preset_fields(rough, &project).expect("same units");
    let given: Vec<String> = fields.iter().map(|(n, v)| format!("{n}={v}")).collect();
    let run = format!(
        "run Pocket(setup=Top, tool=T1, floor=Floor, {})",
        given.join(", ")
    );
    let text = format!("{PROJECT}{run}\n");
    let project = Project::read(&text).expect("the run reads");
    assert_eq!(project.runs.len(), 1);
    assert_eq!(project.runs[0].spindle, 8000.0);
    let inch = Project::read(&PROJECT.replace("units mm", "units inch")).expect("reads");
    assert!(library.preset_fields(rough, &inch).is_err());
}

#[test]
fn presets_fit_a_kind_of_run_and_a_tool() {
    let library = kept();
    let names = |run: &str, tool: &Tool| -> Vec<String> {
        let found = library.presets_for(run, tool);
        found.iter().map(|p| p.name.clone()).collect()
    };
    let t5 = library.tools[0].tool.tool.clone();
    let t7 = library.tools[1].tool.tool.clone();
    assert_eq!(names("Pocket", &t5), ["Rough"]);
    assert_eq!(names("Side", &t5), ["Walls"]);
    assert_eq!(names("Drill", &t7), ["Holes"]);
    assert!(names("Drill", &t5).is_empty());
    // Another end mill is not T5, and is one of its kind.
    let other = Tool::new(bedev_tool::Kind::Endmill, 6.0);
    assert!(names("Pocket", &other).is_empty());
    assert_eq!(names("Side", &other), ["Walls"]);
    let any = Library::read("units mm\npreset Any Face(feed=1)\n").expect("reads");
    assert_eq!(any.presets_for("Face", &other).len(), 1);
    assert!(any.presets_for("Pocket", &other).is_empty());
}

#[test]
fn a_machine_is_written_from_the_projects_folder() {
    let root = std::path::absolute(std::env::temp_dir()).expect("a whole path");
    let library_file = root.join("settings").join("bedev").join("library.txt");
    let library = Library::read(KEPT).expect("reads");
    let mill = &library.machines[0];
    assert_eq!(
        mill.path(&library_file),
        root.join("settings/bedev").join("mills/vmc.machine")
    );
    let project = root.join("jobs").join("bracket").join("main.part");
    assert_eq!(
        Library::machine_text(mill, &library_file, &project),
        "machine \"../../settings/bedev/mills/vmc.machine\""
    );
    let beside = root.join("settings/bedev/mills/main.part");
    assert_eq!(
        Library::machine_text(mill, &library_file, &beside),
        "machine \"vmc.machine\""
    );
    // What is written reads as a project's machine.
    let text = format!(
        "{PROJECT}{}\n",
        Library::machine_text(mill, &library_file, &project)
    );
    assert_eq!(
        Project::read(&text).expect("reads").machine.as_deref(),
        Some("../../settings/bedev/mills/vmc.machine")
    );
}
