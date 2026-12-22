//! What a program says of itself: what it was written from, always, and
//! its header, which a setup may turn off.

use super::setups::FLIPPED;
use super::units::INCH;
use super::*;
use bedev_machine::{Comment, Unit, Writes};

/// The mill, writing comments in round brackets, read from a text with
/// this fingerprint.
fn commenting_mill() -> Machine {
    let mut mill = mill();
    mill.words.comment = Some(Comment {
        opens: "(".to_string(),
        closes: ")".to_string(),
        longest: None,
        capitals: false,
        marks: None,
    });
    mill.fingerprint = Some(0x0123_4567_89ab_cdef);
    mill
}

/// The lines of a program that are comments, without their brackets.
fn comments(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.strip_prefix('(')?.strip_suffix(')'))
        .collect()
}

/// A program without the lines that are comments.
fn bare(text: &str) -> String {
    text.lines()
        .filter(|line| !line.starts_with('('))
        .map(|line| format!("{line}\n"))
        .collect()
}

/// The programs of a text for a machine, one for each setup.
fn programs(text: &str, machine: &Machine) -> Vec<Program> {
    let project = Project::read(text).expect("read").from_file("plate.part");
    let planned = project.plan().expect("planned");
    project.programs(machine, &planned).expect("written")
}

#[test]
fn a_program_says_what_it_was_written_from_and_what_it_holds() {
    let dressed = FLIPPED.replace(
        "tool T5 Endmill(dia=6.0)",
        "tool T5 Endmill(dia=6.0, stickout=25, gauge_len=80.5, holder=\"ER32 short\")\n\
         tool T2 Endmill(dia=6.0)\ntool T9 Endmill(dia=3.175)",
    );
    // The top's run twice, the first time with another tool.
    let back = dressed.find("run Pocket(setup=Back").expect("a run");
    let top = &dressed[dressed.find("run Pocket(setup=Top").expect("a run")..back];
    let two_tools = format!("{}{top}{}", &dressed[..back], &dressed[back..]).replacen(
        "setup=Top, tool=T5",
        "setup=Top, tool=T2",
        1,
    );
    let written = programs(&two_tools, &commenting_mill());
    let print = format!("{:016X}", fingerprint(&two_tools));
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(written.len(), 2);
    let top = comments(&written[0].text);
    assert_eq!(
        top,
        [
            format!("bedev {version}").as_str(),
            format!("project plate.part {print}").as_str(),
            "machine mill.machine 0123456789ABCDEF",
            "setup Top, 2 runs, mm",
            "offsets G54",
            // Each tool the setup uses and no other, by its number.
            "T2 Endmill dia=6",
            "T5 Endmill dia=6 stickout=25 gauge_len=80.5 holder=ER32 short",
            "run 1 Pocket Pit T2",
            "run 2 Pocket Pit T5",
        ]
    );
    let back = comments(&written[1].text);
    assert_eq!(back[..3], top[..3]);
    assert_eq!(
        back[3..],
        [
            "setup Back, 1 run, mm",
            "offsets G55",
            "T5 Endmill dia=6 stickout=25 gauge_len=80.5 holder=ER32 short",
            "run 3 Pocket Well T5",
        ]
    );
    assert!(written.iter().all(|program| program.versions));
    // What is said at the top stands after the machine's first lines
    // and belongs to no run, and each run's comment is the first of its
    // own lines that no run before it wrote.
    let lines: Vec<&str> = written[0].text.lines().collect();
    assert_eq!(lines[0], "%");
    assert_eq!(lines[1], "(bedev 0.1.0)".replace("0.1.0", version));
    let (first, second) = (&written[0].lines[0], &written[0].lines[1]);
    assert_eq!(lines[first.first - 1], "(run 1 Pocket Pit T2)");
    assert_eq!(lines[first.last], "(run 2 Pocket Pit T5)");
    assert!(second.first <= first.last + 1 && first.last < second.last);
}

#[test]
fn a_program_in_inches_says_its_lengths_in_inches() {
    let mut mill = commenting_mill();
    mill.words.start = vec!["%".to_string(), "{units}".to_string()];
    let writes = |unit, word: &str, decimals| Writes {
        unit,
        word: word.to_string(),
        decimals,
        speed_decimals: None,
        feed_decimals: None,
    };
    mill.words.writes = vec![writes(Unit::Mm, "G21", 3), writes(Unit::Inch, "G20", 4)];
    let dressed = INCH.replace("flute_len=0.75", "flute_len=0.75, gauge_len=3.0625");
    let written = programs(&dressed, &mill);
    let said = comments(&written[0].text);
    assert_eq!(
        said[3..6],
        [
            "setup Top, 2 runs, inch",
            "offsets G54",
            "T5 Endmill dia=0.25 gauge_len=3.0625"
        ]
    );
    // The same project on a machine that is given millimetres alone is
    // written in them, and says so.
    let written = programs(&dressed, &commenting_mill());
    let said = comments(&written[0].text);
    assert_eq!(
        said[3..6],
        [
            "setup Top, 2 runs, mm",
            "offsets G54",
            "T5 Endmill dia=6.35 gauge_len=77.7875"
        ]
    );
}

#[test]
fn a_setup_that_turns_its_header_off_still_says_what_it_was_written_from() {
    let mill = commenting_mill();
    let off = FLIPPED.replace("sits=0 0 0)", "sits=0 0 0, header=off)");
    let on = FLIPPED.replace("sits=0 0 0)", "sits=0 0 0, header=on)");
    let quiet = programs(&off, &mill);
    let loud = programs(&on, &mill);
    // Said or left out, a header is on.
    let unsaid = programs(FLIPPED, &mill);
    assert_eq!(comments(&unsaid[0].text)[3..], comments(&loud[0].text)[3..]);
    // Only the second setup has its header.
    assert_eq!(comments(&quiet[0].text).len(), 3);
    assert_eq!(
        comments(&quiet[0].text),
        [
            format!("bedev {}", env!("CARGO_PKG_VERSION")),
            format!("project plate.part {:016X}", fingerprint(&off)),
            "machine mill.machine 0123456789ABCDEF".to_string(),
        ]
    );
    assert_eq!(comments(&quiet[1].text).len(), 7);
    assert!(quiet.iter().all(|program| program.versions));
    // With its header or without, a program is the same lines but for
    // its comments.
    for (quiet, loud) in quiet.iter().zip(&loud) {
        assert_eq!(bare(&quiet.text), bare(&loud.text));
    }
    let fault = |said: &str| {
        Project::read(&FLIPPED.replace("sits=0 0 0)", &format!("sits=0 0 0, {said})")))
            .err()
            .map(|e| (e.line, e.fault))
    };
    assert_eq!(fault("header=no"), Some((5, Fault::Value("header"))));
    assert_eq!(fault("header="), Some((5, Fault::Value("header"))));
    assert_eq!(
        fault("header=on, header=off"),
        Some((5, Fault::Twice("header".to_string())))
    );
}

#[test]
fn a_machine_that_states_no_comment_has_programs_that_say_nothing() {
    let plain = programs(FLIPPED, &mill());
    let said = programs(FLIPPED, &commenting_mill());
    for (plain, said) in plain.iter().zip(&said) {
        assert!(!plain.versions && said.versions);
        assert!(comments(&plain.text).is_empty());
        // The comments are the whole of the difference, and each run's
        // steps are on the lines that say the same.
        assert_eq!(bare(&said.text), plain.text);
        let (with, without): (Vec<&str>, Vec<&str>) =
            (said.text.lines().collect(), plain.text.lines().collect());
        for (wrote, bare) in said.lines.iter().zip(&plain.lines) {
            let moves = |lines: &[&str], at: &[usize]| -> Vec<String> {
                at.iter().map(|at| lines[at - 1].to_string()).collect()
            };
            assert_eq!(moves(&with, &wrote.steps), moves(&without, &bare.steps));
        }
    }
}

#[test]
fn a_program_with_its_comments_reads_back_to_the_poses_of_one_without() {
    let (plain, said) = (mill(), commenting_mill());
    let of = |machine: &Machine| programs(FLIPPED, machine);
    for (plain_program, said_program) in of(&plain).iter().zip(&of(&said)) {
        let read = bedev_machine::read(&said, &said_program.text).expect("read");
        assert_eq!(
            Ok(read),
            bedev_machine::read(&plain, &plain_program.text),
            "the comments are left out"
        );
    }
}

#[test]
fn the_same_project_is_the_same_bytes_and_a_file_however_its_lines_end() {
    let mill = commenting_mill();
    assert_eq!(programs(FLIPPED, &mill), programs(FLIPPED, &mill));
    // The whole program of a project with one setup is that setup's.
    let one = Project::read(POCKET).expect("read").from_file("plate.part");
    let planned = one.plan().expect("planned");
    let whole = one.program(&mill, &planned).expect("written");
    assert_eq!(
        one.programs(&mill, &planned).expect("written")[0].text,
        whole
    );
    // Lines ended as another system ends them are the same text, and so
    // is a text with a byte-order mark before it.
    let ended = FLIPPED.replace('\n', "\r\n");
    assert_ne!(ended, FLIPPED);
    assert_eq!(fingerprint(&ended), fingerprint(FLIPPED));
    assert_eq!(
        fingerprint(&format!("\u{feff}{ended}")),
        fingerprint(FLIPPED)
    );
    assert_eq!(programs(&ended, &mill), programs(FLIPPED, &mill));
    // Any other change is another fingerprint, and the program says it.
    let changed = FLIPPED.replace("dia=6.0", "dia=6.1");
    assert_ne!(fingerprint(&changed), fingerprint(FLIPPED));
    assert_ne!(
        comments(&programs(&changed, &mill)[0].text)[1],
        comments(&programs(FLIPPED, &mill)[0].text)[1]
    );
    // The fingerprint is FNV-1a of 64 bits, by its published values.
    assert_eq!(fingerprint(""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fingerprint("a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fingerprint("foobar"), 0x8594_4171_f739_67e8);
}

#[test]
fn a_program_names_its_files_without_their_folders() {
    let mill = commenting_mill();
    let foldered = FLIPPED.replace("mill.machine", "..\\\\shop/machines\\\\mill.machine");
    let read = |text: &str, file: Option<&str>| {
        let project = Project::read(text).expect("read");
        let project = match file {
            Some(file) => project.from_file(file),
            None => project,
        };
        let planned = project.plan().expect("planned");
        let text = project.programs(&mill, &planned).expect("written")[0]
            .text
            .clone();
        let said: Vec<String> = comments(&text)[1..3]
            .iter()
            .map(|line| {
                line.rsplit_once(' ')
                    .map_or("", |(named, _)| named)
                    .to_string()
            })
            .collect();
        said
    };
    for file in [
        "C:\\Users\\someone\\parts\\plate.part",
        "/home/someone/plate.part",
    ] {
        assert_eq!(
            read(&foldered, Some(file)),
            ["project plate.part", "machine mill.machine"]
        );
    }
    // A text read from no file is said by its fingerprint alone.
    assert_eq!(read(FLIPPED, None), ["project", "machine mill.machine"]);
    let unnamed = programs(FLIPPED, &mill);
    assert!(Project::read(FLIPPED).expect("read").file.is_none());
    assert_eq!(comments(&unnamed[0].text)[1].split(' ').count(), 3);
}
