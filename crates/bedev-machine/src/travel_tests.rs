//! A setup's program held against how far the joints travel, where its
//! tools differ in length.

use bedev_math::P3;
use bedev_path::{Contact, Motion, Path, SetupId, Step, ToolId};

use crate::tests::{lying, upright};
use crate::Restate;
use crate::{emit, emit_lines_in, EmitError, Machine, Run, Unit, Writes};

/// Down, a cut along the first slide and up, of one tool, with the
/// slide along the spindle between `low` and `high`.
fn path(machine: &Machine, tool: u32, first: (f64, f64), low: f64, high: f64) -> Path {
    let step = |first: f64, third: f64, feed: Option<f64>| Step {
        pose: machine.pose(&[first, 1.0, third], P3::ORIGIN),
        motion: match feed {
            None => Motion::Reposition,
            Some(feed) => Motion::Cut {
                contact: Contact::Face,
                feed,
            },
        },
    };
    Path {
        setup: SetupId(0),
        tool: ToolId(tool),
        steps: vec![
            step(first.0, high, None),
            step(first.0, low, Some(300.0)),
            step(first.1, low, Some(800.0)),
            step(first.1, high, None),
        ],
    }
}

fn run(path: &Path, gauge: Option<f64>) -> Run<'_> {
    Run {
        path,
        speed: 3000.0,
        coolant: false,
        offset: 0,
        origin: P3::ORIGIN,
        cutting: Some(0.0),
        gauge,
        restate: Restate::Line,
        dwells: &[],
        pitch: None,
        wear: &[],
    }
}

/// The word of the joint a program is refused for, and how far it is
/// moved, or nothing where the program is written.
fn refused(machine: &Machine, runs: &[Run]) -> Option<(String, f64)> {
    match emit(machine, runs) {
        Ok(_) => None,
        Err(EmitError::Travel {
            word, needs, has, ..
        }) => {
            let travels = machine.joints.iter().find(|j| j.word() == word);
            assert_eq!(travels.map(|j| j.travel()), Some(has));
            Some((word, needs))
        }
        Err(other) => panic!("{other:?}"),
    }
}

fn close(refused: Option<(String, f64)>, word: &str, needs: f64) {
    match refused {
        Some((w, n)) => assert!(w == word && (n - needs).abs() < 1e-9, "{w} over {n}"),
        None => panic!("written, and not refused for {word} over {needs}"),
    }
}

/// A machine whose slide along the spindle travels 300, and the word of
/// that slide: one whose spindle stands along Z, and one whose spindle
/// lies along no axis.
fn machines() -> [(Machine, &'static str); 2] {
    [(upright(), "Z"), (lying(), "W")]
}

#[test]
fn a_long_tool_low_and_a_short_tool_high_fit_where_their_tips_lie_too_far_apart() {
    for (machine, _) in machines() {
        // The tips lie 330 apart end to end. The long tool's gauge line
        // goes from 10 to 50 and the short one's from 150 to 190.
        let long = path(&machine, 1, (0.0, 60.0), -190.0, -150.0);
        let short = path(&machine, 2, (0.0, 60.0), 100.0, 140.0);
        let runs = [run(&long, Some(200.0)), run(&short, Some(50.0))];
        assert_eq!(refused(&machine, &runs), None);
        // One tool whose tip went to all those places would not fit.
        let one = path(&machine, 1, (0.0, 60.0), 100.0, 140.0);
        for gauge in [Some(200.0), Some(50.0), None] {
            let runs = [run(&long, gauge), run(&one, gauge)];
            close(refused(&machine, &runs), machine.joints[2].word(), 330.0);
        }
    }
}

#[test]
fn a_long_tool_high_and_a_short_tool_low_do_not_fit_where_their_tips_lie_near_enough() {
    for (machine, word) in machines() {
        // The tips lie 200 apart end to end. The long tool's gauge line
        // goes from 200 to 300 and the short one's from -50 to 50.
        let long = path(&machine, 1, (0.0, 60.0), 0.0, 100.0);
        let short = path(&machine, 2, (0.0, 60.0), -100.0, 0.0);
        let runs = [run(&long, Some(200.0)), run(&short, Some(50.0))];
        close(refused(&machine, &runs), word, 350.0);
        // In either order.
        let runs = [run(&short, Some(50.0)), run(&long, Some(200.0))];
        close(refused(&machine, &runs), word, 350.0);
        // Tools of one length there fit.
        let runs = [run(&long, Some(50.0)), run(&short, Some(50.0))];
        assert_eq!(refused(&machine, &runs), None);
    }
}

#[test]
fn tools_of_one_length_are_judged_as_one_tool_is() {
    // Whatever one length every tool of a setup has, the setup is
    // refused or written as it is with one tool that states none.
    for (machine, _) in machines() {
        for high in [90.0, 140.0, 149.0, 151.0, 200.0] {
            let low = path(&machine, 1, (0.0, 60.0), -150.0, -100.0);
            let other = path(&machine, 2, (0.0, 60.0), high - 50.0, high);
            let same = path(&machine, 1, (0.0, 60.0), high - 50.0, high);
            let unstated = refused(&machine, &[run(&low, None), run(&same, None)]);
            assert_eq!(unstated.is_some(), high + 150.0 > 300.0);
            for gauge in [0.0, 35.5, 120.0, 400.0] {
                let runs = [run(&low, Some(gauge)), run(&other, Some(gauge))];
                let stated = refused(&machine, &runs);
                assert_eq!(stated.is_some(), unstated.is_some());
                if let (Some((_, stated)), Some((_, unstated))) = (&stated, &unstated) {
                    assert!((stated - unstated).abs() < 1e-9);
                }
            }
        }
    }
}

#[test]
fn a_tool_that_states_no_length_is_held_alone() {
    for (machine, word) in machines() {
        let low = path(&machine, 1, (0.0, 60.0), -190.0, -150.0);
        let high = path(&machine, 2, (0.0, 60.0), 100.0, 140.0);
        // Nothing says how far two tools' tips are measured apart where
        // either states no length, and each alone fits.
        for gauges in [(None, None), (Some(50.0), None), (None, Some(50.0))] {
            let runs = [run(&low, gauges.0), run(&high, gauges.1)];
            assert_eq!(refused(&machine, &runs), None);
        }
        // Every path of the one tool is measured from one place,
        // whatever is cut between them.
        let again = path(&machine, 1, (0.0, 60.0), 100.0, 140.0);
        let between = path(&machine, 2, (0.0, 60.0), 0.0, 10.0);
        for gauge in [None, Some(50.0)] {
            let runs = [run(&low, None), run(&between, gauge), run(&again, None)];
            close(refused(&machine, &runs), word, 330.0);
        }
        // A tool alone that does not fit is refused among tools that do.
        let deep = path(&machine, 3, (0.0, 60.0), -200.0, 105.0);
        let runs = [
            run(&between, Some(50.0)),
            run(&deep, None),
            run(&between, Some(50.0)),
        ];
        close(refused(&machine, &runs), word, 305.0);
    }
}

#[test]
fn a_slide_that_is_not_along_the_spindle_is_judged_whatever_the_tools_lengths() {
    // The first slide of each machine travels across the spindle, 500 on
    // one and 400 on the other.
    for (machine, _) in machines() {
        let travel = machine.joints[0].travel();
        let word = machine.joints[0].word().to_string();
        let near = path(&machine, 1, (0.0, 60.0), -10.0, 10.0);
        let far = path(&machine, 2, (travel - 50.0, travel + 5.0), -10.0, 10.0);
        let within = path(&machine, 2, (travel - 50.0, travel), -10.0, 10.0);
        for gauges in [(Some(200.0), Some(50.0)), (None, None), (Some(80.0), None)] {
            let runs = [run(&near, gauges.0), run(&far, gauges.1)];
            close(refused(&machine, &runs), &word, travel + 5.0);
            let runs = [run(&near, gauges.0), run(&within, gauges.1)];
            assert_eq!(refused(&machine, &runs), None);
        }
    }
}

#[test]
fn what_is_written_is_the_same_whatever_the_tools_lengths() {
    for (machine, _) in machines() {
        let low = path(&machine, 1, (0.0, 60.0), -100.0, -50.0);
        let high = path(&machine, 2, (0.0, 60.0), 0.0, 50.0);
        let text = |gauges: (Option<f64>, Option<f64>)| {
            emit(&machine, &[run(&low, gauges.0), run(&high, gauges.1)]).expect("written")
        };
        let unstated = text((None, None));
        assert_eq!(text((Some(120.0), Some(60.0))), unstated);
        assert_eq!(text((Some(60.0), None)), unstated);
    }
}

#[test]
fn tools_lengths_are_held_against_travel_in_millimetres_whatever_the_unit() {
    let mut machine = upright();
    machine.words.start[1] = "{units}".to_string();
    let writes = |unit: Unit, word: &str, decimals: usize| Writes {
        unit,
        word: word.to_string(),
        decimals,
        speed_decimals: None,
        feed_decimals: None,
    };
    machine.words.writes = vec![writes(Unit::Mm, "G21", 3), writes(Unit::Inch, "G20", 4)];
    let long = path(&machine, 1, (0.0, 60.0), 0.0, 100.0);
    let short = path(&machine, 2, (0.0, 60.0), -100.0, 0.0);
    let runs = [run(&long, Some(200.0)), run(&short, Some(50.0))];
    for unit in [Unit::Mm, Unit::Inch] {
        match emit_lines_in(&machine, &runs, unit).err() {
            Some(EmitError::Travel {
                word, needs, has, ..
            }) => {
                assert_eq!(word, "Z");
                assert!((needs - 350.0).abs() < 1e-9 && (has - 300.0).abs() < 1e-9);
            }
            other => panic!("{other:?}"),
        }
        let fits = [run(&short, Some(200.0)), run(&long, Some(50.0))];
        assert!(emit_lines_in(&machine, &fits, unit).is_ok());
    }
}

#[test]
fn a_refusal_says_where_it_is_measured_at_the_gauge_line() {
    let said = |machine: &Machine, runs: &[Run]| emit(machine, runs).expect_err("refused");
    for (machine, word) in machines() {
        // Tips 200 apart, the gauge lines 350: more than is written.
        let long = path(&machine, 1, (0.0, 60.0), 0.0, 100.0);
        let short = path(&machine, 2, (0.0, 60.0), -100.0, 0.0);
        let stated = said(
            &machine,
            &[run(&long, Some(200.0)), run(&short, Some(50.0))],
        );
        assert!(matches!(stated, EmitError::Travel { at_gauge: true, .. }));
        assert_eq!(
            stated.to_string(),
            format!("the program moves {word} over 350.000 mm, measured at the spindle's gauge line, and the joint travels 300.000 mm")
        );
        // A tool that states no length is measured at its tip, as the
        // program writes it.
        let deep = path(&machine, 3, (0.0, 60.0), -200.0, 105.0);
        for with in [None, Some(50.0)] {
            let alone = said(&machine, &[run(&short, with), run(&deep, None)]);
            assert!(matches!(
                alone,
                EmitError::Travel {
                    at_gauge: false,
                    ..
                }
            ));
            assert_eq!(
                alone.to_string(),
                format!(
                    "the program moves {word} over 305.000 mm and the joint travels 300.000 mm"
                )
            );
        }
        // And so is a slide that does not move the tool along the
        // spindle, whatever its tools state.
        let travel = machine.joints[0].travel();
        let far = path(&machine, 2, (0.0, travel + 5.0), -10.0, 10.0);
        let across = said(&machine, &[run(&long, Some(200.0)), run(&far, Some(50.0))]);
        match across {
            EmitError::Travel { word, at_gauge, .. } => {
                assert!(word == machine.joints[0].word() && !at_gauge)
            }
            other => panic!("{other:?}"),
        }
    }
}
