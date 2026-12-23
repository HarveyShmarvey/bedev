//! Fields, rows and statements put into a project's text and taken out
//! of it.

use super::*;
use bedev_surface::RuledError;

/// A statement's kind, its name, its fields and its rows.
type Says<'a> = (Line, Option<&'a str>, Vec<(&'a str, &'a str)>, Vec<&'a str>);

/// What a statement says, without where it stands.
fn says(placed: &Placed) -> Says<'_> {
    let fields = placed
        .fields
        .iter()
        .map(|f| (f.name.as_str(), f.value.text.as_str()))
        .collect();
    let rows = placed.rows.iter().map(|r| r.text.as_str()).collect();
    (placed.line, placed.name.as_deref(), fields, rows)
}

/// Whether two texts say the same but for the statement at one place.
fn same_but(a: &Project, b: &Project, at: usize) -> bool {
    a.statements.len() == b.statements.len()
        && (0..a.statements.len())
            .filter(|&i| i != at)
            .all(|i| says(&a.statements[i]) == says(&b.statements[i]))
}

/// Whether a statement's kind is one of these.
fn kind(placed: &Placed, of: &[&str]) -> bool {
    placed
        .kind
        .as_ref()
        .is_some_and(|k| of.contains(&k.text.as_str()))
}

/// A field a statement may have and does not, if there is one.
fn spare(placed: &Placed) -> Option<(&'static str, &'static str)> {
    let lacks = |name: &str| placed.fields.iter().all(|f| f.name != name);
    match placed.line {
        Line::Tool if lacks("flute_count") => Some(("flute_count", "2")),
        // A run that drills leaves no stock, and has no field that may
        // stand alone.
        Line::Run if placed.kind.as_ref().is_some_and(|k| k.text == "Drill") => None,
        // A run down a hole that may wait at its depth.
        Line::Run if kind(placed, &["Spot", "Ream", "Bore"]) => {
            lacks("dwell").then_some(("dwell", "0.25"))
        }
        Line::Run if kind(placed, &["Tap"]) => None,
        // A run along an edge leaves none either, and may be led in.
        Line::Run if placed.kind.as_ref().is_some_and(|k| k.text == "Edge") => {
            lacks("lead").then_some(("lead", "0.5"))
        }
        // A run over a floor may leave stock on it, and one round walls
        // may be led in.
        Line::Run if kind(placed, &["Face", "Pocket"]) => {
            lacks("leave_floor").then_some(("leave_floor", "0.25"))
        }
        Line::Run if lacks("lead") => Some(("lead", "0.5")),
        _ => None,
    }
}

#[test]
fn a_field_put_in_stands_after_the_last_field_and_taken_out_gives_the_text_back() {
    let mut put = 0;
    for text in texts() {
        let project = Project::read(&text).expect("read");
        for (at, placed) in project.statements.iter().enumerate() {
            let Some((name, value)) = spare(placed) else {
                continue;
            };
            let out = insert_field(&text, at, name, value).expect("put in");
            // Only new bytes, straight after the last field, on its line.
            let last = placed.fields.last().expect("a field").value.at.end;
            let added = out.len() - text.len();
            assert_eq!(out[..last], text[..last]);
            assert_eq!(out[last + added..], text[last..]);
            let new = &out[last..last + added];
            assert!(new.ends_with(&format!("{name}={value}")), "{new:?}");
            assert!(!new.contains('\n') && new.trim_start().starts_with(','));
            assert_eq!(out.matches("\r\n").count(), text.matches("\r\n").count());
            // It reads, and says the field last of the statement's.
            let read = Project::read(&out).expect("read");
            assert!(same_but(&project, &read, at));
            let (_, _, mut fields, rows) = says(&read.statements[at]);
            assert_eq!(fields.pop(), Some((name, value)));
            assert_eq!((fields, rows), (says(placed).2, says(placed).3));
            assert_eq!(remove_field(&out, at, name), Ok(text.clone()));
            // A field that is there is not put in again.
            assert!(matches!(
                insert_field(&out, at, name, value),
                Err(EditError::Read(ProjectError {
                    fault: Fault::Twice(_),
                    ..
                }))
            ));
            put += 1;
        }
    }
    assert!(put > 40, "{put}");
}

#[test]
fn a_field_taken_out_leaves_the_rest_and_put_back_last_on_its_line_gives_the_text_back() {
    let (mut taken, mut back) = (0, 0);
    for text in texts() {
        let project = Project::read(&text).expect("read");
        for (at, placed) in project.statements.iter().enumerate() {
            for (k, field) in placed.fields.iter().enumerate() {
                // A field the statement must have stays.
                let Ok(out) = remove_field(&text, at, &field.name) else {
                    continue;
                };
                taken += 1;
                let read = Project::read(&out).expect("read");
                assert!(same_but(&project, &read, at));
                let (_, _, mut fields, rows) = says(placed);
                fields.remove(k);
                assert_eq!(
                    (fields, rows),
                    (says(&read.statements[at]).2, says(placed).3)
                );
                assert!(out.len() < text.len());
                assert_eq!(out.lines().count(), text.lines().count());
                assert!(!out.contains(",)") && !out.contains(", )"));
                // Put back, it is the last field. Where it was the last,
                // on the line of the one before it and after the
                // separator the statement uses, that is the text.
                let again = insert_field(&out, at, &field.name, &field.value.text).expect("put");
                let was_last = k + 1 == placed.fields.len();
                let between = k.checked_sub(1).map(|b| {
                    let from = placed.fields[b].value.at.end;
                    let to = field.value.at.start - field.name.len() - 1;
                    &text[from..to]
                });
                if was_last && between == Some(", ") {
                    assert_eq!(again, text);
                    back += 1;
                }
            }
        }
    }
    assert!(taken > 10 && back > 3, "{taken} {back}");
}

/// A tool written with each of its fields on a line of its own.
const TALL: &str = "\
units mm
stock Box(w=10, l=10, h=10, x=0, y=0, z=0)
tool T5 Endmill(
    dia=10.0,
    flute_len=22,   # long
    stickout=30
)
tool T6 Endmill( dia = 6.0 ,flute_len=20 ,  stickout=25 )
";

#[test]
fn a_field_is_put_in_with_the_separator_its_statement_uses_and_taken_out_with_its_own() {
    for end in ["\n", "\r\n"] {
        let text = TALL.replace('\n', end);
        let lines = |wanted: &str| wanted.replace('\n', end);
        let with = |from: &str, to: &str| {
            assert!(text.contains(&lines(from)), "{from}");
            text.replacen(&lines(from), &lines(to), 1)
        };
        // No two fields of the first tool share a line: a comma and a
        // space.
        assert_eq!(
            insert_field(&text, 2, "flute_count", "2"),
            Ok(with("stickout=30\n", "stickout=30, flute_count=2\n"))
        );
        // The second tool's last two are apart by a comma and two spaces.
        assert_eq!(
            insert_field(&text, 3, "flute_count", "2"),
            Ok(with("stickout=25 )", "stickout=25 ,  flute_count=2 )"))
        );
        // A field alone on its line goes with the line, and the last,
        // which had no comma, takes the comma before it.
        assert_eq!(
            remove_field(&text, 2, "stickout"),
            Ok(with(",   # long\n    stickout=30\n", "   # long\n"))
        );
        // One with a comment beside it leaves the comment.
        assert_eq!(
            remove_field(&text, 2, "flute_len"),
            Ok(with("    flute_len=22,   # long", "       # long"))
        );
        let short = remove_field(&text, 2, "flute_len").expect("taken");
        assert_eq!(
            remove_field(&short, 2, "stickout"),
            Ok(with(
                "dia=10.0,\n    flute_len=22,   # long\n    stickout=30\n",
                "dia=10.0\n       # long\n"
            ))
        );
        // On a line with others: with what stood before it, or after it
        // when it was the first.
        assert_eq!(
            remove_field(&text, 3, "stickout"),
            Ok(with(",flute_len=20 ,  stickout=25 )", ",flute_len=20 )"))
        );
        assert_eq!(
            remove_field(&text, 3, "flute_len"),
            Ok(with("6.0 ,flute_len=20 ,  stick", "6.0 ,  stick"))
        );
    }
}

#[test]
fn a_field_that_cannot_be_put_in_or_taken_out_is_refused() {
    let project = Project::read(POCKET).expect("read");
    let run = project.statement(Line::Run, 0).expect("a run");
    let tool = project.statement(Line::Tool, 0).expect("a tool");
    assert_eq!(
        insert_field(POCKET, 99, "leave_floor", "1"),
        Err(EditError::NoStatement(99))
    );
    assert_eq!(
        remove_field(POCKET, 99, "leave_floor"),
        Err(EditError::NoStatement(99))
    );
    // `units` has no bracket.
    assert_eq!(
        insert_field(POCKET, 0, "leave_floor", "1"),
        Err(EditError::NoBracket)
    );
    assert_eq!(
        remove_field(POCKET, 0, "leave_floor"),
        Err(EditError::NoBracket)
    );
    assert_eq!(
        remove_field(POCKET, run, "leave_floor"),
        Err(EditError::NoSpot)
    );
    for (name, value) in [
        ("leave_floor", "1, chord=2"),
        ("leave_floor", "1\nx=2"),
        ("lea,ve", "1"),
        ("leave_floor", " 1"),
    ] {
        assert_eq!(
            insert_field(POCKET, run, name, value),
            Err(EditError::NotOneValue),
            "{name}={value}"
        );
    }
    // A bracket or a comment in it leaves the statement's own bracket
    // unclosed or closed twice.
    for value in ["1)", "1 # one", "(1"] {
        assert!(matches!(
            insert_field(POCKET, run, "leave_floor", value),
            Err(EditError::Read(ProjectError {
                fault: Fault::Bracket | Fault::Open { .. },
                ..
            }))
        ));
    }
    let refused = |made: Result<String, EditError>| match made {
        Err(EditError::Read(e)) => e.fault,
        other => panic!("{other:?}"),
    };
    // A field the statement does not have, one whose value is not what
    // it holds, and one the statement must have.
    assert_eq!(
        refused(insert_field(POCKET, run, "depth", "1")),
        Fault::Field("depth".to_string())
    );
    assert_eq!(
        refused(insert_field(POCKET, run, "leave_floor", "much")),
        Fault::Value("leave_floor")
    );
    assert_eq!(
        refused(insert_field(POCKET, run, "chord", "0.01")),
        Fault::NoCorner
    );
    assert_eq!(
        refused(remove_field(POCKET, run, "feed")),
        Fault::Missing("feed")
    );
    assert_eq!(
        refused(remove_field(POCKET, tool, "dia")),
        Fault::Missing("dia")
    );
    assert!(remove_field(POCKET, tool, "flute_len").is_ok());
}

/// The row half way between two others.
fn between(a: &str, b: &str) -> String {
    let at = |row: &str| -> Vec<f64> {
        row.split_whitespace()
            .map(|n| n.parse().expect("a number"))
            .collect()
    };
    let (a, b) = (at(a), at(b));
    format!("{} {}", 0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1]))
}

#[test]
fn a_row_put_in_is_the_row_at_its_place_and_taken_out_gives_the_text_back() {
    let (mut put, mut taken) = (0, 0);
    for text in texts() {
        let project = Project::read(&text).expect("read");
        for (at, placed) in project.statements.iter().enumerate() {
            if placed.line != Line::Curve {
                continue;
            }
            let count = placed.rows.len();
            // A circle has no rows, and takes none.
            if count == 0 {
                assert!(insert_row(&text, at, 0, "1 2").is_err());
                continue;
            }
            for index in 0..=count {
                // A corner on the side between two corners turns the
                // outline nowhere new.
                let (a, b) = (
                    &placed.rows[(index + count - 1) % count].text,
                    &placed.rows[index % count].text,
                );
                // Where that side is an arc, or the corner would part
                // an arc from the corner it leaves, the corner half way
                // is not on the outline.
                if a.starts_with("arc") || b.starts_with("arc") {
                    continue;
                }
                let row = between(a, b);
                let out = match insert_row(&text, at, index, &row) {
                    // Ruled walls join each piece of one loop to a piece
                    // of the other: a corner put in one alone parts them.
                    Err(EditError::Read(e))
                        if matches!(e.fault, Fault::Ruled(RuledError::Pieces { .. })) =>
                    {
                        continue
                    }
                    out => out.expect("put in"),
                };
                let read = Project::read(&out).expect("read");
                assert!(same_but(&project, &read, at));
                let (_, _, fields, mut rows) = says(placed);
                rows.insert(index, &row);
                assert_eq!(
                    says(&read.statements[at]),
                    (Line::Curve, placed.name.as_deref(), fields, rows)
                );
                assert!(out.matches("\r\n").count() >= text.matches("\r\n").count());
                assert_eq!(out.contains("\r\n"), text.contains("\r\n"));
                assert_eq!(remove_row(&out, at, index), Ok(text.clone()), "{index}");
                put += 1;
            }
            for index in 0..count {
                // A loop that must keep the row keeps it.
                let Ok(out) = remove_row(&text, at, index) else {
                    continue;
                };
                let read = Project::read(&out).expect("read");
                assert!(same_but(&project, &read, at));
                let (_, _, fields, mut rows) = says(placed);
                rows.remove(index);
                assert_eq!(says(&read.statements[at]).2, fields);
                assert_eq!(says(&read.statements[at]).3, rows);
                assert!(out
                    .lines()
                    .all(|line| !line.trim().is_empty() || text.lines().any(|l| l == line)));
                taken += 1;
            }
            assert_eq!(
                insert_row(&text, at, count + 1, "1 2"),
                Err(EditError::NoSpot)
            );
            assert_eq!(remove_row(&text, at, count), Err(EditError::NoSpot));
        }
    }
    assert!(put > 100 && taken > 50, "{put} {taken}");
}

#[test]
fn a_row_gets_a_line_of_its_own_where_its_neighbour_has_one_and_shares_one_where_it_does_not() {
    let project = Project::read(ODD).expect("read");
    let rim = project.statement(Line::Curve, 0).expect("a curve");
    let with = |from: &str, to: &str| {
        assert!(ODD.contains(from), "{from}");
        Ok(ODD.replacen(from, to, 1))
    };
    // Before a row that shares its line: on that line.
    assert_eq!(
        insert_row(ODD, rim, 0, "20 50"),
        with("frame=Deep, 20 20,", "frame=Deep, 20 50, 20 20,")
    );
    assert_eq!(
        insert_row(ODD, rim, 1, "50 20"),
        with("20 20, 80 20 ", "20 20, 50 20, 80 20 ")
    );
    // Before one alone on its line: on a line like it.
    assert_eq!(
        insert_row(ODD, rim, 2, "80 50"),
        with("    80 80\n", "    80 50\n    80 80\n")
    );
    // The last row shares its line with the bracket.
    assert_eq!(
        insert_row(ODD, rim, 3, "50 80"),
        with("    20 80)", "    50 80, 20 80)")
    );
    assert_eq!(
        insert_row(ODD, rim, 4, "20 50"),
        with("    20 80)", "    20 80, 20 50)")
    );
    // Taken out: with its separator, or with its line.
    assert_eq!(remove_row(ODD, rim, 0), with("Deep, 20 20, 80", "Deep, 80"));
    assert_eq!(remove_row(ODD, rim, 2), with("    80 80\n", ""));
    // After a last row alone on its line: on a line below it.
    let curve = project.statement(Line::Curve, 0).expect("a curve");
    let pocket = Project::read(POCKET).expect("read");
    let rim = pocket.statement(Line::Curve, 0).expect("a curve");
    assert_eq!(curve, rim);
    assert_eq!(
        insert_row(POCKET, rim, 4, "20 50"),
        Ok(POCKET.replacen("    20 80\n", "    20 80\n    20 50\n", 1))
    );
    for row in ["", "1 2, 3 4", "u=1", "1 2\n3 4"] {
        assert_eq!(
            insert_row(POCKET, rim, 1, row),
            Err(EditError::NotOneValue),
            "{row:?}"
        );
    }
    assert!(matches!(
        insert_row(POCKET, rim, 1, "1 2 3"),
        Err(EditError::Read(ProjectError {
            fault: Fault::Row(_),
            ..
        }))
    ));
    assert_eq!(insert_row(POCKET, 0, 0, "1 2"), Err(EditError::NoBracket));
}

/// A statement that reads anywhere in any project, on two lines.
const NEW: &str = "frame Zz(origin=0 0 0,\n    normal=0 0 1, u=1 0 0)   # new";

#[test]
fn a_statement_put_in_stands_beside_the_one_named_and_taken_out_gives_the_text_back() {
    for text in texts() {
        let project = Project::read(&text).expect("read");
        let count = project.statements.len();
        for at in 0..count {
            for below in [false, true] {
                let out = if below {
                    insert_after(&text, at, NEW)
                } else {
                    insert_before(&text, at, NEW)
                }
                .expect("put in");
                let made = at + usize::from(below);
                let read = Project::read(&out).expect("read");
                assert_eq!(read.statements.len(), count + 1);
                let new = &read.statements[made];
                assert_eq!((new.line, new.name.as_deref()), (Line::Frame, Some("Zz")));
                assert_eq!(new.last, new.first + 1);
                // Beside the statement named, with nothing between.
                let beside = &read.statements[if below { made - 1 } else { made + 1 }];
                if below {
                    assert_eq!(new.first, beside.last + 1);
                } else {
                    assert_eq!(new.last + 1, beside.first);
                }
                for (i, was) in project.statements.iter().enumerate() {
                    let is = &read.statements[i + usize::from(i >= made)];
                    assert_eq!(says(is), says(was));
                }
                // The new lines end as the text's do.
                assert_eq!(out.ends_with('\n'), text.ends_with('\n'));
                let ends = |t: &str| (t.matches("\r\n").count(), t.matches('\n').count());
                let (dos, all) = (ends(&out).0 - ends(&text).0, ends(&out).1 - ends(&text).1);
                assert_eq!(all, 2);
                assert_eq!(dos, if text.contains("\r\n") { 2 } else { 0 });
                assert_eq!(remove_statement(&out, made), Ok(text.clone()));
            }
        }
    }
}

#[test]
fn a_statement_taken_out_and_put_back_gives_the_text_back_and_one_still_named_stays() {
    let (mut taken, mut named, mut back) = (0, 0, 0);
    for text in texts() {
        let project = Project::read(&text).expect("read");
        let count = project.statements.len();
        let lines: Vec<&str> = text.lines().collect();
        for (at, placed) in project.statements.iter().enumerate() {
            let out = match remove_statement(&text, at) {
                Ok(out) => out,
                Err(EditError::Read(e)) => {
                    // The one line every project has, or something
                    // another statement names.
                    match e.fault {
                        Fault::Lacks(_) => {}
                        Fault::NoSuch { name, .. } => {
                            assert_eq!(placed.name.as_deref(), Some(name.as_str()));
                            named += 1;
                        }
                        other => panic!("{other:?}"),
                    }
                    continue;
                }
                Err(other) => panic!("{other:?}"),
            };
            taken += 1;
            let read = Project::read(&out).expect("read");
            assert_eq!(read.statements.len(), count - 1);
            assert_eq!(out.ends_with('\n'), text.ends_with('\n'));
            assert_eq!(
                out.lines().count(),
                lines.len() - (placed.last - placed.first + 1)
            );
            for (i, is) in read.statements.iter().enumerate() {
                assert_eq!(
                    says(is),
                    says(&project.statements[i + usize::from(i >= at)])
                );
            }
            // Put back beside a neighbour it stood against, it is where
            // it was.
            let own = lines[placed.first - 1..placed.last].join("\n");
            let neighbours =
                |i: usize| project.statements[i].last + 1 == project.statements[i + 1].first;
            if at > 0 && neighbours(at - 1) {
                assert_eq!(insert_after(&out, at - 1, &own), Ok(text.clone()));
                back += 1;
            }
            if at + 1 < count && neighbours(at) {
                assert_eq!(insert_before(&out, at, &own), Ok(text.clone()));
                back += 1;
            }
        }
    }
    assert!(
        taken > 30 && named > 100 && back > 30,
        "{taken} {named} {back}"
    );
}

#[test]
fn what_is_not_one_statement_is_not_put_in() {
    for new in [
        "",
        "# only a comment",
        "units mm\nunits mm",
        "frame Zz(origin=0 0 0, normal=0 0 1, u=1 0 0)\nframe Zy(origin=0 0 0, normal=0 0 1, u=1 0 0)",
    ] {
        for at in 0..3 {
            assert_eq!(insert_before(POCKET, at, new), Err(EditError::NotOneStatement));
            assert_eq!(insert_after(POCKET, at, new), Err(EditError::NotOneStatement));
        }
    }
    // A bracket left open takes the statements below into it.
    assert!(insert_before(POCKET, 2, "frame Zz(origin=0 0 0,").is_err());
    assert!(matches!(
        insert_after(POCKET, 2, "frame Deep(origin=0 0 0, normal=0 0 1, u=1 0 0)"),
        Err(EditError::Read(ProjectError {
            fault: Fault::Named(_),
            ..
        }))
    ));
    assert_eq!(
        insert_before(POCKET, 99, NEW),
        Err(EditError::NoStatement(99))
    );
    assert_eq!(
        insert_after(POCKET, 99, NEW),
        Err(EditError::NoStatement(99))
    );
    assert_eq!(
        remove_statement(POCKET, 99),
        Err(EditError::NoStatement(99))
    );
    // A comment with the statement comes with it.
    let out = insert_before(
        POCKET,
        2,
        "# over it\nframe Zz(origin=0 0 0, normal=0 0 1, u=1 0 0)",
    )
    .expect("put in");
    assert!(out.contains("# over it\nframe Zz("));
}

#[test]
fn any_statement_moved_after_any_other_stands_just_below_it() {
    for text in texts() {
        let project = Project::read(&text).expect("read");
        let count = project.statements.len();
        for at in 0..count {
            assert_eq!(move_after(&text, at, at).as_deref(), Ok(text.as_str()));
            for after in (0..count).filter(|&after| after != at) {
                let out = move_after(&text, at, after).expect("moved");
                let moved = Project::read(&out).expect("read");
                assert_eq!(out.len(), text.len());
                assert_eq!(out.ends_with('\n'), text.ends_with('\n'));
                assert_eq!(out.matches("\r\n").count(), text.matches("\r\n").count());
                let mut was: Vec<&str> = text.lines().collect();
                let mut is: Vec<&str> = out.lines().collect();
                was.sort_unstable();
                is.sort_unstable();
                assert_eq!(is, was);
                let now = if after > at { after } else { after + 1 };
                let (old, new) = (&project.statements[at], &moved.statements[now]);
                assert_eq!(says(new), says(old));
                // Nothing stands between it and the one it follows.
                let above = &moved.statements[now - 1];
                assert_eq!(says(above), says(&project.statements[after]));
                assert_eq!(new.first, above.last + 1);
            }
        }
    }
    assert_eq!(move_after(POCKET, 9, 0), Err(EditError::NoStatement(9)));
    assert_eq!(move_after(POCKET, 0, 9), Err(EditError::NoStatement(9)));
}

#[test]
fn a_run_moved_after_the_next_lands_below_it_and_a_comment_over_that_one_stays_over_it() {
    let text = faced().replacen("run Pocket(", "# the pocket\nrun Pocket(", 1);
    let project = Project::read(&text).expect("read");
    let face = project.statement(Line::Run, 0).expect("a run");
    let pocket = project.statement(Line::Run, 1).expect("a run");
    let out = move_after(&text, face, pocket).expect("moved");
    let moved = Project::read(&out).expect("read");
    assert_eq!(moved.runs[0].cut, project.runs[1].cut);
    assert_eq!(moved.runs[1].cut, project.runs[0].cut);
    let first = moved.statement(Line::Run, 0).expect("a run");
    let line = moved.statements[first].first;
    assert_eq!(out.lines().nth(line - 2), Some("# the pocket"));
    // Moved before the pocket it stands under the comment.
    let under = move_before(&text, face, Some(pocket)).expect("moved");
    assert!(under.contains("# the pocket\nrun Face("));
}

#[test]
fn what_stands_as_one_value_or_one_row_is_what_an_edit_takes_as_one() {
    let read = Project::read(POCKET).expect("reads");
    let stock = read.statements.iter().position(|s| s.line == Line::Stock);
    let drawn = read.statements.iter().position(|s| !s.rows.is_empty());
    let (stock, drawn) = (stock.expect("a stock"), drawn.expect("a curve"));
    // Refused for how it is written, not for what it says.
    let unwritten = |changed: Result<String, EditError>| match changed {
        Err(EditError::NotOneValue) => true,
        Err(EditError::Read(e)) => matches!(
            e.fault,
            Fault::Bracket | Fault::Open { .. } | Fault::Twice(_)
        ),
        _ => false,
    };
    for typed in [
        "5",
        "climb",
        "0 0 1",
        "H1 H2",
        "\"ER20\"",
        "",
        "5, lift=2",
        "5)",
        "5 # fast",
        "(5",
        " 5",
        "5 ",
        "5\n6",
        "a=b",
        "twenty",
        "arc 1 2 ccw",
        "20 20, 30 30",
        "frame=Deck",
        "20 # 20",
    ] {
        let set = set(POCKET, stock, Spot::Field("w"), typed);
        assert_eq!(is_value(typed), !unwritten(set), "value {typed:?}");
        if !typed.is_empty() {
            let put = insert_row(POCKET, drawn, 0, typed);
            assert_eq!(is_row(typed), !unwritten(put), "row {typed:?}");
        }
    }
    for value in ["5", "climb", "0 0 1", "H1 H2", "\"ER20\""] {
        assert!(is_value(value), "{value}");
    }
    for value in ["5, lift=2", "5)", "5 # fast", "(5", "5 "] {
        assert!(!is_value(value), "{value}");
    }
    for row in ["20 20", "arc 1 2 ccw", "twenty"] {
        assert!(is_row(row), "{row}");
    }
    for row in ["", "20 20, 30 30", "20 20)", "frame=Deck", "20 # 20"] {
        assert!(!is_row(row), "{row}");
    }
}

/// The pocket with a setup no run is cut in, and under the run a
/// fixture of each setup.
fn two_setups() -> String {
    let setup = "setup Top(offset=G54, sits=1 2 3)\n";
    let two = POCKET.replacen(
        setup,
        &format!("{setup}setup Spare(offset=G55, sits=0 0 0)\n"),
        1,
    );
    two + "fixture Jaw Box(setup=Top, w=30, l=100, h=40, x=100, y=0, z=5)\n\
           fixture Stop Box(setup=Spare, w=30, l=100, h=40, x=100, y=0, z=5)\n\
           fixture Pin Cylinder(setup=Spare, dia=8, h=12,\n    base=-10 50 0, axis=0 0 3)\n"
}

/// The line, from one, that begins with this.
fn line_that(text: &str, begins: &str) -> usize {
    let at = text.lines().position(|line| line.starts_with(begins));
    at.unwrap_or_else(|| panic!("{begins}")) + 1
}

#[test]
fn a_refusal_names_the_line_of_the_text_before_the_change() {
    let text = two_setups();
    let project = Project::read(&text).expect("read");
    let no_such = |line: usize, what: &'static str, name: &str| {
        Err(EditError::Read(ProjectError {
            line,
            fault: Fault::NoSuch {
                what,
                name: name.to_string(),
            },
        }))
    };
    // A setup taken out from over the fixtures that name it.
    let setup = project.statement(Line::Setup, 1).expect("a setup");
    let stop = line_that(&text, "fixture Stop");
    assert_eq!(stop, 23);
    assert_eq!(
        remove_statement(&text, setup),
        no_such(stop, "setup", "Spare")
    );
    assert_eq!(
        remove_statement(&text, setup).unwrap_err().to_string(),
        "line 23: no setup named `Spare` is declared"
    );
    // A tool taken out from over the run that names it.
    let tool = project.statement(Line::Tool, 0).expect("a tool");
    let run = line_that(&text, "run Pocket");
    assert_eq!(remove_statement(&text, tool), no_such(run, "tool", "T5"));
    // A statement put in over one of its name: the one that was there
    // is the second of the name.
    let frame = project.statement(Line::Frame, 0).expect("a frame");
    let again = "frame Deep(origin=0 0 0,\n normal=0 0 1,\n u=1 0 0)";
    let deep = line_that(&text, "frame Deep");
    for put in [
        insert_before(&text, frame, again),
        insert_after(&text, tool, again),
    ] {
        assert_eq!(
            put,
            Err(EditError::Read(ProjectError {
                line: deep,
                fault: Fault::Named("Deep".to_string()),
            }))
        );
    }
    // What the change itself wrote is named by the line it was put at:
    // under the last line, that line.
    let last = project.statements.len() - 1;
    let lines = text.lines().count();
    assert_eq!(
        insert_after(
            &text,
            last,
            "fixture Far Box(setup=Away, w=1, l=1, h=1, x=0, y=0, z=0)"
        ),
        no_such(lines, "setup", "Away")
    );
    // Rows taken out, each with its line, until the loop bounds
    // nothing: said by the line the surface stood on.
    let rim = project.statement(Line::Curve, 0).expect("a curve");
    let mut less = text.clone();
    let refused = loop {
        match remove_row(&less, rim, 0) {
            Ok(out) => less = out,
            Err(refused) => break refused,
        }
    };
    let EditError::Read(e) = refused else {
        panic!("{refused:?}")
    };
    assert!(less.len() < text.len());
    assert_eq!(e.line, line_that(&less, "surface Floor"), "{e:?}");
    // Fields written together, one of which takes a line out.
    let pin = project.statement(Line::Fixture, 2).expect("a fixture");
    assert_eq!(
        set_fields(&text, pin, &[("axis", None), ("setup", Some("Away"))]),
        no_such(line_that(&text, "fixture Pin"), "setup", "Away")
    );
}

#[test]
fn a_setup_is_taken_out_with_the_fixtures_that_name_it() {
    for text in [two_setups(), two_setups().replace('\n', "\r\n")] {
        let project = Project::read(&text).expect("read");
        let setup = project.statement(Line::Setup, 1).expect("a setup");
        let out = remove_setup(&text, setup).expect("taken out");
        let kept: String = text
            .split_inclusive('\n')
            .filter(|line| !line.contains("Spare") && !line.contains("base=-10"))
            .collect();
        assert_eq!(out, kept);
        let read = Project::read(&out).expect("read");
        assert_eq!(read.setups.len(), 1);
        assert_eq!(read.setups[0].fixtures.len(), 1);
        assert_eq!(read.statements.len(), project.statements.len() - 3);
        // A setup a run is cut in stays, with its fixtures, and why is
        // said by the run's line.
        let top = project.statement(Line::Setup, 0).expect("a setup");
        let run = line_that(&text, "run Pocket");
        let refused = |line: usize| {
            Err(EditError::Read(ProjectError {
                line,
                fault: Fault::NoSuch {
                    what: "setup",
                    name: "Top".to_string(),
                },
            }))
        };
        assert_eq!(remove_setup(&text, top), refused(run));
        // Alone, it stays for the fixture that names it.
        assert_eq!(
            remove_statement(&out, top),
            refused(line_that(&out, "fixture Jaw"))
        );
        // A statement that is no setup is taken out as any is.
        for at in 0..project.statements.len() {
            if project.statements[at].line != Line::Setup {
                assert_eq!(remove_setup(&text, at), remove_statement(&text, at));
            }
        }
        assert_eq!(remove_setup(&text, 99), Err(EditError::NoStatement(99)));
    }
    // The text's last line with no line end: the line that becomes the
    // last has none either.
    let text = two_setups();
    let open = text.trim_end();
    let project = Project::read(open).expect("read");
    let setup = project.statement(Line::Setup, 1).expect("a setup");
    let out = remove_setup(open, setup).expect("taken out");
    assert_eq!(
        out,
        remove_setup(&text, setup).expect("taken out").trim_end()
    );
}
