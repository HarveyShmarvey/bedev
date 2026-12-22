//! A setup's sheet: it says what its program says, and what the program
//! does not.

use super::setups::FLIPPED;
use super::*;
use bedev_machine::Comment;

/// The mill, writing comments in round brackets, with a rate for each
/// slide and a time for a tool change, read from a text with this
/// fingerprint.
fn sheet_mill() -> Machine {
    let mut mill = mill();
    mill.words.comment = Some(Comment {
        opens: "(".to_string(),
        closes: ")".to_string(),
        longest: None,
        capitals: false,
        marks: None,
    });
    let rate = |word: &str, rate: f64| (word.to_string(), rate);
    mill.words.rapid_rates = vec![rate("X", 30000.0), rate("Y", 30000.0), rate("Z", 20000.0)];
    mill.words.tool_change_time = Some(6.0);
    mill.fingerprint = Some(0x0123_4567_89ab_cdef);
    mill
}

/// The part cut in two setups, the first with three runs: two with a
/// tool that states how it is held and one with a tool that states
/// nothing of it. `top` is what the first setup says besides.
fn three_runs(top: &str) -> String {
    let dressed = FLIPPED
        .replace(
            "tool T5 Endmill(dia=6.0)",
            "tool T5 Endmill(dia=6.0, flute_len=18, stickout=25, gauge_len=80.5, holder=\"ER32 short\")\n\
             tool T9 Endmill(dia=4.0)",
        )
        .replace(
            "setup Top(offset=G54, sits=0 0 0)",
            &format!("setup Top(offset=G54, sits=0 0 0{top})"),
        );
    assert!(dressed.contains("T9") && dressed.contains(&format!("sits=0 0 0{top})")));
    let back = dressed.find("run Pocket(setup=Back").expect("a run");
    let run = &dressed[dressed.find("run Pocket(setup=Top").expect("a run")..back];
    let other = run.replace("tool=T5", "tool=T9");
    format!("{}{run}{other}{}", &dressed[..back], &dressed[back..])
}

/// A text's programs for a machine and their sheets.
fn sheets(text: &str, machine: &Machine) -> (Vec<Program>, Vec<Sheet>) {
    let project = Project::read(text).expect("read").from_file("plate.part");
    let planned = project.plan().expect("planned");
    let programs = project.programs(machine, &planned).expect("written");
    let checks = Checks {
        engagement: false,
        ..Checks::ALL
    };
    let report = project
        .report(&planned, checks, TOLERANCE)
        .expect("checked");
    let sheets = project.sheets(machine, &programs, &report).expect("sheets");
    (programs, sheets)
}

/// The lines of a program that are comments, without their brackets.
fn comments(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.strip_prefix('(')?.strip_suffix(')'))
        .collect()
}

#[test]
fn a_sheet_holds_the_runs_the_tools_and_the_time_its_program_does() {
    let (programs, sheets) = sheets(&three_runs(""), &sheet_mill());
    assert_eq!((programs.len(), sheets.len()), (2, 2));
    for (program, sheet) in programs.iter().zip(&sheets) {
        let said = comments(&program.text);
        // Each run by the number the program's comment gives it, with
        // its kind, what it cuts and its tool.
        let runs: Vec<String> = sheet
            .runs
            .iter()
            .map(|run| format!("run {} {} {} {}", run.number, run.kind, run.cuts, run.tool))
            .collect();
        let of_program: Vec<&str> = said
            .iter()
            .copied()
            .filter(|c| c.starts_with("run "))
            .collect();
        assert_eq!(runs, of_program);
        assert_eq!(runs.len(), program.runs.len());
        // The tools the program's header lists, whatever their order.
        let mut tools: Vec<&str> = sheet.tools.iter().map(|t| t.name.as_str()).collect();
        tools.sort_unstable();
        let mut listed: Vec<&str> = said
            .iter()
            .filter(|c| c.starts_with('T'))
            .filter_map(|c| c.split(' ').next())
            .collect();
        listed.sort_unstable();
        assert_eq!(tools, listed);
        // The offset and the setup.
        assert!(said.contains(&format!("offsets {}", sheet.setup.offset).as_str()));
        // The whole time, and each run's.
        assert_eq!(sheet.time, program.time());
        let times: Vec<PathTime> = sheet.runs.iter().map(|run| run.time).collect();
        assert_eq!(times, program.times);
        let known: f64 = times.iter().map(PathTime::known).sum();
        assert!((sheet.time.known() - known).abs() < 1e-12);
        // Each run begins where the program's lines for it do.
        let lines: Vec<&str> = program.text.lines().collect();
        assert_eq!(sheet.lines, lines.len());
        for (run, wrote) in sheet.runs.iter().zip(&program.lines) {
            assert_eq!((run.begins, run.ends), (wrote.first, wrote.last));
        }
        assert_eq!(sheet.top + 1, sheet.runs[0].begins);
    }
    // The first setup's tools in the order they are first used.
    let names: Vec<&str> = sheets[0].tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["T5", "T9"]);
    let numbers: Vec<usize> = sheets[0].runs.iter().map(|run| run.number).collect();
    assert_eq!(numbers, [1, 2, 3]);
    assert_eq!(sheets[1].runs[0].number, 4);
}

#[test]
fn a_sheet_names_what_it_was_written_from_as_its_program_does() {
    let (programs, sheets) = sheets(&three_runs(""), &sheet_mill());
    for (program, sheet) in programs.iter().zip(&sheets) {
        let said = comments(&program.text);
        let digits = |print: Option<u64>| format!("{:016X}", print.expect("a fingerprint"));
        let machine = sheet.from.machine.as_ref().expect("a machine");
        let from = [
            format!("bedev {}", sheet.from.version),
            format!(
                "project {} {}",
                sheet.from.project.file.as_deref().expect("a name"),
                digits(sheet.from.project.fingerprint)
            ),
            format!(
                "machine {} {}",
                machine.file.as_deref().expect("a name"),
                digits(machine.fingerprint)
            ),
        ];
        assert_eq!(said[..3], from);
        assert!(sheet.matched);
        // And the sheet's text says each of them.
        let text = sheet.text();
        for line in &from {
            let words: Vec<&str> = line.split(' ').skip(1).collect();
            assert!(text.contains(&words.join("  ")), "{line}\n{text}");
        }
    }
    // A program that cannot hold a comment says none of it, and its
    // sheet says that it does not.
    let mut silent = sheet_mill();
    silent.words.comment = None;
    let (_, sheets) = self::sheets(&three_runs(""), &silent);
    assert!(!sheets[0].matched);
    assert!(sheets[0]
        .text()
        .contains("it does not say what it was written from"));
}

#[test]
fn the_same_project_gives_the_same_sheet_in_plain_characters() {
    let text = three_runs(", once=tool offset");
    let (_, first) = sheets(&text, &sheet_mill());
    let (_, second) = sheets(&text, &sheet_mill());
    assert_eq!(first, second);
    for (first, second) in first.iter().zip(&second) {
        let text = first.text();
        assert_eq!(text, second.text());
        assert!(text.ends_with('\n'));
        for line in text.lines() {
            assert!(line.chars().all(|c| (' '..='~').contains(&c)), "{line}");
            assert_eq!(line, line.trim_end());
        }
    }
    // What is not of those characters is written as one that is.
    let odd = text.replace("ER32 short", "ER32 \u{e9}t\u{e9}");
    let (_, sheets) = sheets(&odd, &sheet_mill());
    assert!(sheets[0].text().contains("ER32 ?t?"));
}

/// The lines of a program from a run's first to the one before its
/// first move.
fn readied<'a>(program: &'a Program, run: &SheetRun) -> Vec<&'a str> {
    let lines = program.text.lines().skip(run.begins - 1);
    lines.take_while(|line| !line.starts_with("G00 ")).collect()
}

#[test]
fn a_run_marked_whole_begins_with_every_line_that_readies_its_tool() {
    let ready = |run: &SheetRun, offset: &str| {
        let tool = run.tool.trim_start_matches('T');
        [
            format!("T{tool} M06"),
            offset.to_string(),
            "S3000.000 M03".to_string(),
        ]
    };
    // With nothing said once, every run is whole.
    let (programs, sheets) = self::sheets(&three_runs(""), &sheet_mill());
    for (program, sheet) in programs.iter().zip(&sheets) {
        for run in &sheet.runs {
            assert!(run.whole(), "run {}", run.number);
            let lines = readied(program, run);
            for line in ready(run, &sheet.setup.offset) {
                assert!(lines.contains(&line.as_str()), "{line} in {lines:?}");
            }
        }
    }
    // With the tool and the offset said once, a run is whole exactly
    // where its lines hold them all, and says what it leaves out.
    let (programs, sheets) = self::sheets(&three_runs(", once=tool offset"), &sheet_mill());
    let (program, sheet) = (&programs[0], &sheets[0]);
    let whole: Vec<bool> = sheet.runs.iter().map(SheetRun::whole).collect();
    assert_eq!(whole, [true, false, false]);
    for run in &sheet.runs {
        let lines = readied(program, run);
        let ready = ready(run, "G54");
        let held = ready.iter().filter(|line| lines.contains(&line.as_str()));
        assert_eq!(held.count() == ready.len(), run.whole(), "{lines:?}");
        for line in &ready {
            let left = run.left_out.ready.contains(line);
            assert_eq!(left, !lines.contains(&line.as_str()), "{line}");
        }
    }
    assert_eq!(sheet.runs[1].left_out.ready, ["T5 M06", "G54"]);
    assert_eq!(sheet.runs[2].left_out.ready, ["G54"]);
    let text = sheet.text();
    assert!(
        text.contains("run 2 at line") && text.contains("does not say `T5 M06` and `G54`."),
        "{text}"
    );
    assert!(text.contains("says once  tool offset"), "{text}");
    // No run's lines hold what the program begins with.
    for line in program.text.lines().take(sheet.top) {
        assert!(line == "%" || line.starts_with('('), "{line}");
    }
    // The other setup says nothing once and is whole.
    assert!(sheets[1].runs[0].whole());
}

#[test]
fn a_tool_that_states_no_length_says_so() {
    let (_, sheets) = sheets(&three_runs(""), &sheet_mill());
    let sheet = &sheets[0];
    let (held, bare) = (&sheet.tools[0], &sheet.tools[1]);
    assert_eq!(
        (held.flute_len, held.stickout, held.gauge_len),
        (Some(18.0), Some(25.0), Some(80.5))
    );
    assert_eq!(held.holder.as_deref(), Some("ER32 short"));
    assert_eq!(
        (bare.flute_len, bare.stickout, bare.gauge_len, &bare.holder),
        (None, None, None, &None)
    );
    let text = sheet.text();
    let row = |name: &str| {
        let row = text.lines().find(|line| line.starts_with(name));
        row.unwrap_or_else(|| panic!("{name} in {text}"))
            .to_string()
    };
    let cells = |row: &str| -> Vec<String> {
        let cells = row.split("  ").filter(|cell| !cell.is_empty());
        cells.map(|cell| cell.trim().to_string()).collect()
    };
    assert_eq!(
        cells(&row("T5 ")),
        ["T5", "Endmill", "6", "18", "25", "80.5", "ER32 short"]
    );
    assert_eq!(
        cells(&row("T9 ")),
        [
            "T9",
            "Endmill",
            "4",
            "not stated",
            "not stated",
            "not stated",
            "not stated"
        ]
    );
    // What of a tool no run could judge is said of it.
    assert!(held.unjudged.is_empty() || !held.unjudged.contains(&bedev_verify::BodyPart::Shank));
    assert!(bare.unjudged.contains(&bedev_verify::BodyPart::Holder));
    assert!(text.contains("`T9` does not state its"), "{text}");
}

#[test]
fn a_sheet_says_how_the_setup_holds_the_part_and_how_finely_it_was_checked() {
    let text = three_runs("").replace(
        "setup Back(offset=G55, sits=0 0 0,",
        "setup Back(offset=G55, sits=120 80.5 -300,",
    );
    let (_, sheets) = sheets(&text, &sheet_mill());
    let (top, back) = (&sheets[0], &sheets[1]);
    assert_eq!(
        (top.setup.name.as_str(), top.setup.offset.as_str()),
        ("Top", "G54")
    );
    assert!(top.setup.stand_in);
    assert_eq!(top.setup.axis, V3::Z);
    assert!(top
        .text()
        .contains("sits       0 0 0  a stand-in: the place is not known"));
    // A setup that turns the part over has the tool along the part's -Z.
    assert!(!back.setup.stand_in);
    assert_eq!(back.setup.sits, P3::new(120.0, 80.5, -300.0));
    assert_eq!(back.setup.axis, V3::new(0.0, 0.0, -1.0));
    let said = back.text();
    assert!(said.contains("sits       120 80.5 -300\n"), "{said}");
    assert!(
        said.contains("tool axis  0 0 -1  in the part's frame"),
        "{said}"
    );
    // The blank is the project's, and the check is the report's.
    let project = Project::read(&text).expect("read");
    assert_eq!(top.blank, project.stock);
    assert!(
        said.contains("Box   60 40 20\nfrom  0 0 -20\nto    60 40 0\n"),
        "{said}"
    );
    assert_eq!(top.fineness, project.fineness(TOLERANCE).expect("a blank"));
    assert!(said.contains(&top.fineness.to_string()));
    assert!(said.contains("findings: none"));
    // What was found is said where a program was written with it.
    let mut found = top.clone();
    found.runs[1].findings = 2;
    assert!(found.text().contains("FINDINGS: 2 findings, in run 2."));
}

#[test]
fn a_sheet_is_not_made_of_runs_that_were_not_checked() {
    let project = Project::read(&three_runs("")).expect("read");
    let planned = project.plan().expect("planned");
    let programs = project.programs(&sheet_mill(), &planned).expect("written");
    let report = project
        .report(&planned, Checks::NONE, TOLERANCE)
        .expect("checked");
    assert_eq!(
        project.sheets(&sheet_mill(), &programs, &report),
        Err(SheetError::Unchecked {
            line: project.runs[0].line
        })
    );
}

#[test]
fn a_sheet_says_how_much_of_each_run_is_in_air_where_the_report_does() {
    let text = three_runs("");
    let project = Project::read(&text).expect("read").from_file("plate.part");
    let planned = project.plan().expect("planned");
    let machine = sheet_mill();
    let programs = project.programs(&machine, &planned).expect("written");
    let sheets = |air: bool| {
        let checks = Checks {
            engagement: false,
            air,
            ..Checks::ALL
        };
        let report = project
            .report(&planned, checks, TOLERANCE)
            .expect("checked");
        let sheets = project
            .sheets(&machine, &programs, &report)
            .expect("sheets");
        (report, sheets)
    };
    let (report, with) = sheets(true);
    let air = report.air.expect("measured");
    for (program, sheet) in programs.iter().zip(&with) {
        // Each run's is the report's own, and no more than its cutting.
        for (run, i) in sheet.runs.iter().zip(program.runs.clone()) {
            assert_eq!(run.air, Some(air[i].air));
            assert!(air[i].air.minutes <= air[i].cuts.minutes);
        }
        let text = sheet.text();
        let head = text
            .lines()
            .find(|line| line.starts_with("run "))
            .expect("the runs' head");
        assert!(head.contains("  cutting  in air  "), "{head}");
        assert!(text.contains("\nin air: the part of a run's cutting"));
    }
    // The second pocket of the first setup goes where the first went.
    let again = with[0].runs[1].air.expect("measured");
    assert_eq!(again, air[1].air);
    assert!(again.length > 0.9 * air[1].cuts.length, "{:?}", air[1]);
    // Where the report does not say it, neither does the sheet.
    let (_, without) = sheets(false);
    for (with, without) in with.iter().zip(&without) {
        assert!(without.runs.iter().all(|run| run.air.is_none()));
        let text = without.text();
        assert!(!text.contains("in air"), "{text}");
        // Every line that is not of the runs or the note is the same.
        let with = with.text();
        for line in text.lines().filter(|line| !line.contains("cutting")) {
            let kept = with.lines().any(|other| other == line);
            let of_a_run = line.starts_with(|c: char| c == ' ' || c.is_ascii_digit());
            assert!(kept || of_a_run, "{line}");
        }
    }
}
