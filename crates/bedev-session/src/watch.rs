//! The order of the work of watching a project's file: the text that is
//! owed is planned, the project's file is looked at, and the machine's
//! file only while the project's holds the text last read. What is done
//! with a text, a part and a fault is the work of whoever watches.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use crate::caught::caught;
use crate::follow::{Followed, Look};
use crate::plan::{Held, LoadError};

/// What came of planning a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Came {
    /// Every run of it is planned, and it is handed over.
    Whole,
    /// Planning it was given up, for it was no longer wanted.
    GivenUp,
    /// It does not read or cannot be planned, and that is handed over.
    Refused,
}

/// The work of whoever watches a project's file, done in the order
/// [`Turns`] gives it. But for [`Work::plan`], each says whether more is
/// wanted: false ends the watch.
pub trait Work {
    /// The project held from one text of the file to the next.
    fn held(&mut self) -> &mut Held;

    /// Reads and plans `text` and hands over what comes of it, asking
    /// `wanted` again and again meanwhile, and giving it up once that
    /// says no. Nothing when no more is wanted of the watch.
    fn plan(&mut self, text: &str, wanted: &dyn Fn() -> bool) -> Option<Came>;

    /// Whatever is done from one look at the files to the next.
    fn between(&mut self) -> bool;

    /// Writes the program of the project held again, from the machine's
    /// file as it now is ([`Held::machine_again`]), and hands it over
    /// while `current`: while what was last handed over is of the text
    /// the project's file holds.
    fn reprogram(&mut self, current: bool) -> bool;

    /// Hands over that the project's file can no longer be read, or that
    /// the work panicked.
    fn fault(&mut self, why: LoadError) -> bool;
}

/// What a watch on a project's file keeps from one look at the file to
/// the next.
#[derive(Debug)]
pub struct Turns {
    /// The project's file, followed from one look at it to the next.
    file: Followed,
    /// The text whose runs have yet to be planned.
    owed: Option<String>,
    /// True while what was handed over is of the text the file holds.
    current: bool,
    /// How long is waited between two looks when nothing is owed.
    poll: Duration,
}

impl Turns {
    /// A watch on a file that was read, which owes the planning of the
    /// text read from it.
    pub fn new(file: Followed, poll: Duration) -> Turns {
        Turns {
            owed: file.text().map(str::to_string),
            file,
            current: false,
            poll,
        }
    }

    /// Takes turn after turn until `stop` is set or no more is wanted. A
    /// turn that panics is handed over as a fault: what it was reading
    /// is given up, and whatever the file is next saved as is read.
    pub fn run(mut self, work: &mut impl Work, stop: &AtomicBool) {
        while !stop.load(Ordering::Relaxed) {
            let went = caught(|| self.turn(work, stop));
            let on = went.unwrap_or_else(|panicked| {
                self.current = false;
                self.file.forget();
                work.fault(LoadError::Panicked(panicked))
            });
            if !on {
                break;
            }
        }
    }

    /// Plans the text that is owed, or waits a moment, and then looks at
    /// the project's file and the machine's. False once nothing more is
    /// wanted.
    pub fn turn(&mut self, work: &mut impl Work, stop: &AtomicBool) -> bool {
        if let Some(text) = self.owed.take() {
            let file = &self.file;
            let wanted = || !stop.load(Ordering::Relaxed) && file.unchanged();
            let Some(came) = work.plan(&text, &wanted) else {
                return false;
            };
            self.current = came == Came::Whole;
            // The file has changed again, and what it holds now is read
            // below: planned in the place of this, or this again when it
            // is the same.
            if came == Came::GivenUp {
                self.file.forget();
            }
        } else {
            thread::park_timeout(self.poll);
        }
        if stop.load(Ordering::Relaxed) || !work.between() {
            return false;
        }
        match self.file.look(stop) {
            // A text read anew is planned for the machine's file as it
            // then is, so that file is not looked at for the text before.
            Look::Text(text) => {
                self.owed = Some(text);
                return true;
            }
            Look::Same => {}
            Look::Gone(why) => {
                self.current = false;
                if !work.fault(LoadError::File(why)) {
                    return false;
                }
            }
        }
        // The machine's file is no part of the project's text, and the
        // program is written from it: when it changes, is made or goes,
        // the program is written again. Which setups reach what is the
        // machine's to say too: a text it refuses or refuses no longer
        // is read again.
        let held = work.held();
        if held.machine_changed() {
            if held.reach_changed() {
                self.owed = self.file.text().map(str::to_string);
            } else {
                return work.reprogram(self.current);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    use crate::caught::Panicked;

    const PART: &str = "\
units mm
machine \"mill.machine\"
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=100 170 -220)
frame Floor(origin=0 0 -5, normal=0 0 1, u=1 0 0)
curve Inner Loop(frame=Floor
    15 15
    45 15
    45 45
    15 45
)
surface Pit Region(loop=Inner)
run Pocket(setup=Top, tool=T1, floor=Pit, stepover=4.0, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    /// Work that plans as the core does, hands nothing over, and keeps
    /// what it was asked for, in order.
    struct Asked {
        held: Held,
        did: Vec<String>,
    }

    impl Work for Asked {
        fn held(&mut self) -> &mut Held {
            &mut self.held
        }

        fn plan(&mut self, text: &str, wanted: &dyn Fn() -> bool) -> Option<Came> {
            assert!(!text.contains("trips"), "tripped");
            let step = text.lines().find(|line| line.contains("stepover"));
            let step = step.and_then(|line| line.split("stepover=").nth(1));
            let step = step.and_then(|rest| rest.split(',').next()).unwrap_or("?");
            self.did.push(format!("plan {step}"));
            let Ok(mut begun) = self.held.begin(text) else {
                return Some(Came::Refused);
            };
            while begun.left() {
                if !wanted() {
                    return Some(Came::GivenUp);
                }
                if begun.wait(Duration::from_millis(5)).is_err() {
                    return Some(Came::Refused);
                }
            }
            self.held.hold(begun.whole().expect("every run is planned"));
            Some(Came::Whole)
        }

        fn between(&mut self) -> bool {
            true
        }

        fn reprogram(&mut self, current: bool) -> bool {
            assert!(self.held.machine_again().is_some());
            self.did.push(format!("program {current}"));
            true
        }

        fn fault(&mut self, why: LoadError) -> bool {
            self.did.push(match why {
                LoadError::File(_) => "gone".to_string(),
                LoadError::Panicked(Panicked(said)) => format!("panicked: {said}"),
                other => panic!("{other}"),
            });
            true
        }
    }

    /// A project's file and its machine's in a folder of this test's own,
    /// watched, with what is asked of the watch kept.
    fn watched(name: &str) -> (PathBuf, PathBuf, Turns, Asked) {
        let dir = std::env::temp_dir().join(format!("bedev-turns-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (file, machine) = (dir.join("p.part"), dir.join("mill.machine"));
        std::fs::write(&machine, mill()).unwrap();
        std::fs::write(&file, PART).unwrap();
        let held = Held::read(file.to_string_lossy().into_owned(), PART).unwrap();
        let turns = Turns::new(Followed::open(&file).unwrap(), Duration::ZERO);
        let did = Vec::new();
        (file, machine, turns, Asked { held, did })
    }

    fn mill() -> String {
        let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases");
        std::fs::read_to_string(cases.join("mill.machine")).unwrap()
    }

    /// Takes turns until nothing is owed and a look finds nothing new.
    fn settle(turns: &mut Turns, work: &mut Asked) {
        let stop = AtomicBool::new(false);
        loop {
            let before = work.did.len();
            assert!(turns.turn(work, &stop));
            if turns.owed.is_none() && work.did.len() == before {
                return;
            }
        }
    }

    #[test]
    fn a_text_and_a_machine_changed_at_once_are_planned_once_and_no_program_is_of_the_text_before()
    {
        let (file, machine, mut turns, mut work) = watched("at-once");
        settle(&mut turns, &mut work);
        assert_eq!(work.did, ["plan 4.0"]);

        // The machine's file alone: the program is written again, of the
        // text the file holds.
        std::fs::write(&machine, format!("{}tool_change_time 6\n", mill())).unwrap();
        settle(&mut turns, &mut work);
        assert_eq!(work.did, ["plan 4.0", "program true"]);

        // Both between two looks: the new text is planned, and nothing
        // is written of the text before with the new machine.
        std::fs::write(&machine, format!("{}tool_change_time 12\n", mill())).unwrap();
        std::fs::write(&file, PART.replace("stepover=4.0", "stepover=6.25")).unwrap();
        settle(&mut turns, &mut work);
        assert_eq!(work.did[2..], ["plan 6.25"]);
        assert!(!work.held.machine_changed());

        // A machine whose rates the paths depend on asks for the text
        // again.
        let rates = "rapid_rate X 60000\nrapid_rate Y 60000\nrapid_rate Z 60000\n";
        let skips = PART.replace("-220)", "-220, skip=stretches)");
        std::fs::write(&file, &skips).unwrap();
        settle(&mut turns, &mut work);
        std::fs::write(&machine, format!("{}{rates}", mill())).unwrap();
        settle(&mut turns, &mut work);
        assert_eq!(work.did[3..], ["plan 4.0", "plan 4.0"]);
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn a_file_that_goes_is_said_once_and_the_machine_is_then_of_no_text_handed_over() {
        let (file, machine, mut turns, mut work) = watched("gone");
        settle(&mut turns, &mut work);
        std::fs::remove_file(&file).unwrap();
        settle(&mut turns, &mut work);
        assert_eq!(work.did, ["plan 4.0", "gone"]);
        std::fs::write(&machine, format!("{}tool_change_time 6\n", mill())).unwrap();
        settle(&mut turns, &mut work);
        assert_eq!(work.did[2..], ["program false"]);
        // It is back as it was, and is planned again.
        std::fs::write(&file, PART).unwrap();
        settle(&mut turns, &mut work);
        assert_eq!(work.did[3..], ["plan 4.0"]);
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn a_turn_that_panics_is_a_fault_and_the_next_save_is_read_though_it_is_the_same_text() {
        let (file, _, turns, mut work) = watched("panics");
        std::fs::write(&file, PART.replace("units mm", "units mm # trips")).unwrap();
        let stop = AtomicBool::new(false);
        let tripped = Turns::new(Followed::open(&file).unwrap(), Duration::ZERO);
        drop(turns);
        thread::scope(|scope| {
            let (work, stop, file) = (&mut work, &stop, &file);
            let watch = scope.spawn(move || {
                let mut ends = Ends { work, stop, at: 2 };
                tripped.run(&mut ends, stop);
            });
            // Saved as it was, it would be no new text were it not
            // forgotten.
            thread::sleep(Duration::from_millis(50));
            std::fs::write(file, PART.replace("units mm", "units mm # trips")).unwrap();
            watch.join().unwrap();
        });
        assert_eq!(work.did, ["panicked: tripped", "panicked: tripped"]);
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    /// Work that stops the watch once `at` things were asked of it.
    struct Ends<'a> {
        work: &'a mut Asked,
        stop: &'a AtomicBool,
        at: usize,
    }

    impl Work for Ends<'_> {
        fn held(&mut self) -> &mut Held {
            self.work.held()
        }

        fn plan(&mut self, text: &str, wanted: &dyn Fn() -> bool) -> Option<Came> {
            self.work.plan(text, wanted)
        }

        fn between(&mut self) -> bool {
            true
        }

        fn reprogram(&mut self, current: bool) -> bool {
            self.work.reprogram(current)
        }

        fn fault(&mut self, why: LoadError) -> bool {
            self.work.fault(why);
            if self.work.did.len() == self.at {
                self.stop.store(true, Ordering::Relaxed);
            }
            true
        }
    }
}
