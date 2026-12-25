//! The one runner of the window's work off the thread that draws. A job
//! is one declaration, an `impl` of [`Job`]: what it does on its thread,
//! what the window does with what it gives, and how it stands to others of
//! its kind. The window asks for one with [`Jobs::ask`], the host hands
//! what was asked for to the [`Runner`] after each frame, and each
//! [`Answer`] comes back through the event loop to [`Window::answer`].
//!
//! What lives as long as the window or the project it shows is no job: the
//! watch on the project's file with what measures it, the watch on the
//! library's file, and what writes the file the window remembers in.

use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};

use crate::away::away;
use crate::caught::{caught, Panicked};
use crate::Window;

/// How the jobs of one kind stand to each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Order {
    /// Each is begun at once on a thread of its own, and what an older one
    /// gives is nothing once a newer is asked for. Closing the window waits
    /// for none of them. It is for work that only finds something out: why
    /// an older one failed is not said either.
    Newest,
    /// Each is begun at once on a thread of its own, and each is heard,
    /// whatever was asked for since. Closing the window waits for none of
    /// them.
    AtOnce,
    /// One after another on one thread, each heard. Closing the window
    /// waits until those asked for are done; one that may take long asks
    /// [`To::closing`].
    InTurn,
}

/// A kind of work done off the thread that draws.
pub(crate) trait Job: Send + Sized + 'static {
    /// What the kind goes by, as its thread and the timing say it. No two
    /// kinds share one.
    const NAME: &'static str;
    const ORDER: Order;
    /// What it gives the window.
    type Made: Send + 'static;

    /// Does the work, on a thread of its kind, and gives what came of it
    /// to `to`, as many times as there is something to give.
    fn work(self, to: &mut To<'_, Self>);

    /// Takes in what was given, on the thread that draws, or that the work
    /// panicked.
    fn take(window: &mut Window, made: Result<Self::Made, Panicked>);
}

/// Where a job gives what it makes.
pub(crate) struct To<'a, J> {
    serial: u64,
    place: &'a Place,
    send: &'a mut dyn FnMut(Answer) -> bool,
    of: PhantomData<fn(J)>,
}

impl<J: Job> To<'_, J> {
    /// Hands this over to the window. False once the window has closed or
    /// is closing, and has no use for more.
    pub fn give(&mut self, made: J::Made) -> bool {
        (self.send)(Answer::of::<J>(self.serial, Ok(made))) && !self.closing()
    }

    /// True once the window is closing.
    pub fn closing(&self) -> bool {
        self.place.closing.load(Ordering::Relaxed)
    }

    /// The folder the sidecar is installed in.
    pub fn sidecar(&self) -> &Path {
        &self.place.sidecar
    }
}

/// What every job may ask of where it runs.
struct Place {
    sidecar: PathBuf,
    /// True once the window is closing.
    closing: AtomicBool,
}

/// What a job gave, on its way to the window.
pub(crate) struct Answer {
    name: &'static str,
    serial: u64,
    take: Box<dyn FnOnce(&mut Window) + Send>,
}

impl Answer {
    pub fn of<J: Job>(serial: u64, made: Result<J::Made, Panicked>) -> Self {
        Self {
            name: J::NAME,
            serial,
            take: Box::new(move |window| J::take(window, made)),
        }
    }

    /// The name of the kind of job that gave it.
    pub fn name(&self) -> &'static str {
        self.name
    }
}

impl std::fmt::Debug for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Answer({} {})", self.name, self.serial)
    }
}

/// A job of any kind.
trait Erased: std::any::Any + Send {
    fn run(self: Box<Self>, serial: u64, place: &Place, send: &mut dyn FnMut(Answer) -> bool);
}

impl<J: Job> Erased for J {
    fn run(self: Box<Self>, serial: u64, place: &Place, send: &mut dyn FnMut(Answer) -> bool) {
        let worked = caught(|| {
            self.work(&mut To {
                serial,
                place,
                send: &mut *send,
                of: PhantomData,
            });
        });
        if let Err(panicked) = worked {
            send(Answer::of::<J>(serial, Err(panicked)));
        }
    }
}

/// A job that was asked for and has yet to be begun.
pub(crate) struct Asked {
    name: &'static str,
    order: Order,
    serial: u64,
    job: Box<dyn Erased>,
}

/// What the window asked to be done, and which answers it still wants.
#[derive(Default)]
pub(crate) struct Jobs {
    asked: Vec<Asked>,
    /// How many jobs were ever asked for: the serial of the last.
    count: u64,
    /// For a kind, the serial of the oldest job whose answers are wanted.
    since: Vec<(&'static str, u64)>,
}

impl Jobs {
    /// Asks for a job to be done.
    pub fn ask<J: Job>(&mut self, job: J) {
        if J::ORDER == Order::Newest {
            self.forget::<J>();
        }
        self.count += 1;
        self.asked.push(Asked {
            name: J::NAME,
            order: J::ORDER,
            serial: self.count,
            job: Box::new(job),
        });
    }

    /// Has nothing more to do with what was asked of this kind so far: a
    /// job not begun is not, and what one that was gives is nothing.
    pub fn forget<J: Job>(&mut self) {
        self.asked.retain(|asked| asked.name != J::NAME);
        self.since.retain(|(name, _)| *name != J::NAME);
        self.since.push((J::NAME, self.count + 1));
    }

    /// What was asked for since this was last called, to be begun.
    pub fn asked(&mut self) -> Vec<Asked> {
        std::mem::take(&mut self.asked)
    }

    /// True while this answer is one of a job whose answers are wanted.
    fn wants(&self, answer: &Answer) -> bool {
        let since = self.since.iter().find(|(name, _)| *name == answer.name);
        since.is_none_or(|(_, since)| answer.serial >= *since)
    }
}

impl Window {
    /// Takes in what a job gave, unless it is out of date. What is not
    /// taken may be large, and is let go of off this thread.
    pub(crate) fn answer(&mut self, answer: Answer) {
        if self.project.jobs.wants(&answer) {
            (answer.take)(self);
        } else {
            away(answer.take);
        }
    }
}

/// The thread that does the jobs of one kind in turn.
struct Row {
    name: &'static str,
    jobs: mpsc::Sender<Asked>,
    thread: JoinHandle<()>,
}

/// What takes what a job gave from its thread to the window.
pub(crate) trait Hand: Clone + Send + 'static {
    /// False once the window has closed and wants nothing more.
    fn hand(&self, answer: Answer) -> bool;
}

/// What begins the window's jobs, and hands over what each gives.
pub(crate) struct Runner<S> {
    send: S,
    place: Arc<Place>,
    rows: Vec<Row>,
}

/// Starts a thread that goes by the name of a kind of job.
fn begin(name: &str, work: impl FnOnce() + Send + 'static) -> JoinHandle<()> {
    let named = thread::Builder::new().name(format!("bedev {name}"));
    named
        .spawn(work)
        .expect("the system starts a thread for the window's work")
}

impl<S: Hand> Runner<S> {
    /// `sidecar` is the folder the sidecar is installed in.
    pub fn new(sidecar: PathBuf, send: S) -> Self {
        Self {
            send,
            place: Arc::new(Place {
                sidecar,
                closing: AtomicBool::new(false),
            }),
            rows: Vec::new(),
        }
    }

    /// Begins a job, or puts it after those of its kind that are to be
    /// done before it.
    pub fn begin(&mut self, asked: Asked) {
        let (place, send) = (self.place.clone(), self.send.clone());
        if asked.order != Order::InTurn {
            begin(asked.name, move || {
                asked
                    .job
                    .run(asked.serial, &place, &mut |answer| send.hand(answer));
            });
            return;
        }
        let at = self.rows.iter().position(|row| row.name == asked.name);
        let at = at.unwrap_or_else(|| {
            let (jobs, coming) = mpsc::channel::<Asked>();
            let thread = begin(asked.name, move || {
                for asked in coming {
                    asked
                        .job
                        .run(asked.serial, &place, &mut |answer| send.hand(answer));
                }
            });
            self.rows.push(Row {
                name: asked.name,
                jobs,
                thread,
            });
            self.rows.len() - 1
        });
        // The thread ends only when this is dropped.
        let _ = self.rows[at].jobs.send(asked);
    }
}

/// The jobs done in turn are finished before the window is gone.
impl<S> Drop for Runner<S> {
    fn drop(&mut self) {
        self.place.closing.store(true, Ordering::Relaxed);
        for row in self.rows.drain(..) {
            drop(row.jobs);
            let _ = row.thread.join();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::remembered::Remembered;
    use crate::scene::Shapes;
    use crate::Show;
    use std::time::{Duration, Instant};

    impl Hand for mpsc::Sender<Answer> {
        fn hand(&self, answer: Answer) -> bool {
            self.send(answer).is_ok()
        }
    }

    impl Jobs {
        /// The first job of a kind that has yet to be begun, with its
        /// serial, taken from what was asked for.
        pub(crate) fn taken<J: Job>(&mut self) -> Option<(u64, J)> {
            let at = self.asked.iter().position(|asked| asked.name == J::NAME)?;
            let asked = self.asked.remove(at);
            let job: Box<dyn std::any::Any> = asked.job;
            Some((asked.serial, *job.downcast::<J>().ok()?))
        }
    }

    impl Window {
        /// Does all that was asked for here, and all that is asked for
        /// because of it, and takes in what comes of it.
        pub(crate) fn work(&mut self) {
            let place = nowhere();
            while !self.project.jobs.asked.is_empty() {
                for asked in self.project.jobs.asked() {
                    let mut came = Vec::new();
                    asked.job.run(asked.serial, &place, &mut |answer| {
                        came.push(answer);
                        true
                    });
                    came.into_iter().for_each(|answer| self.answer(answer));
                }
            }
        }
    }

    pub(crate) fn window() -> Window {
        let show = Show::Solids(Arc::new(Shapes(Vec::new())));
        Window::new(show, Remembered::default())
    }

    const WAIT: Duration = Duration::from_secs(10);

    pub(crate) fn runner() -> (Runner<mpsc::Sender<Answer>>, mpsc::Receiver<Answer>) {
        let (send, got) = mpsc::channel();
        (Runner::new(PathBuf::new(), send), got)
    }

    /// All that work of a kind of job gives, in its order.
    pub(crate) fn given<J: Job>(work: impl FnOnce(&mut To<'_, J>)) -> Vec<Answer> {
        given_as(1, work)
    }

    /// As [`given`], for the job of this serial.
    pub(crate) fn given_as<J: Job>(serial: u64, work: impl FnOnce(&mut To<'_, J>)) -> Vec<Answer> {
        let mut came = Vec::new();
        work(&mut To {
            serial,
            place: &nowhere(),
            send: &mut |answer| {
                came.push(answer);
                true
            },
            of: PhantomData,
        });
        came
    }

    fn nowhere() -> Place {
        Place {
            sidecar: PathBuf::new(),
            closing: AtomicBool::new(false),
        }
    }

    /// Hands all the window asked for to the runner, as the host does.
    pub(crate) fn begun(runner: &mut Runner<mpsc::Sender<Answer>>, window: &mut Window) {
        for asked in window.project.jobs.asked() {
            runner.begin(asked);
        }
    }

    const NEWEST: u8 = 0;
    const AT_ONCE: u8 = 1;
    const IN_TURN: u8 = 2;

    /// Says its word once it is let, or panics with it.
    struct Says<const ORDER: u8> {
        word: &'static str,
        after: Option<mpsc::Receiver<()>>,
        panics: bool,
    }

    impl<const ORDER: u8> Says<ORDER> {
        fn at_once(word: &'static str) -> Self {
            Self {
                word,
                after: None,
                panics: false,
            }
        }
    }

    impl<const ORDER: u8> Job for Says<ORDER> {
        const NAME: &'static str = ["says", "says at once", "says in turn"][ORDER as usize];
        const ORDER: Order = [Order::Newest, Order::AtOnce, Order::InTurn][ORDER as usize];
        type Made = &'static str;

        fn work(self, to: &mut To<'_, Self>) {
            if let Some(after) = self.after {
                let _ = after.recv();
            }
            assert!(!self.panics, "{}", self.word);
            to.give(self.word);
        }

        /// What was said is kept where the window keeps the programs'
        /// files.
        fn take(window: &mut Window, made: Result<&'static str, Panicked>) {
            let said = made.map_or_else(|why| why.to_string(), str::to_string);
            window.project.wrote.push(said.into());
        }
    }

    fn said(window: &Window) -> Vec<String> {
        let said = window.project.wrote.iter();
        said.map(|said| said.display().to_string()).collect()
    }

    #[test]
    fn what_an_older_job_gives_never_takes_the_place_of_what_a_newer_gave() {
        let (mut runner, got) = runner();
        let mut window = window();
        let (go, after) = mpsc::channel();
        window.project.jobs.ask(Says::<NEWEST> {
            after: Some(after),
            ..Says::at_once("older")
        });
        begun(&mut runner, &mut window);
        window.project.jobs.ask(Says::<NEWEST>::at_once("newer"));
        begun(&mut runner, &mut window);
        // The older is still at it, and the newer does not wait for it.
        window.answer(got.recv_timeout(WAIT).unwrap());
        assert_eq!(said(&window), ["newer"]);
        go.send(()).unwrap();
        window.answer(got.recv_timeout(WAIT).unwrap());
        assert_eq!(said(&window), ["newer"]);
    }

    #[test]
    fn jobs_done_at_once_wait_for_no_other_and_each_is_heard() {
        let (mut runner, got) = runner();
        let mut window = window();
        let (go, after) = mpsc::channel();
        window.project.jobs.ask(Says::<AT_ONCE> {
            after: Some(after),
            ..Says::at_once("older")
        });
        window.project.jobs.ask(Says::<AT_ONCE>::at_once("newer"));
        begun(&mut runner, &mut window);
        window.answer(got.recv_timeout(WAIT).unwrap());
        assert_eq!(said(&window), ["newer"]);
        go.send(()).unwrap();
        window.answer(got.recv_timeout(WAIT).unwrap());
        assert_eq!(said(&window), ["newer", "older"]);
    }

    #[test]
    fn of_jobs_asked_for_between_two_frames_only_the_newest_is_begun() {
        let mut window = window();
        window.project.jobs.ask(Says::<NEWEST>::at_once("older"));
        window.project.jobs.ask(Says::<NEWEST>::at_once("newer"));
        // Another kind is not its business.
        window.project.jobs.ask(Says::<IN_TURN>::at_once("other"));
        assert_eq!(window.project.jobs.asked.len(), 2);
        window.work();
        assert_eq!(said(&window), ["newer", "other"]);
    }

    #[test]
    fn jobs_done_in_turn_are_each_heard_in_the_order_they_were_asked_for() {
        let (mut runner, got) = runner();
        let mut window = window();
        let (go, after) = mpsc::channel();
        window.project.jobs.ask(Says::<IN_TURN> {
            after: Some(after),
            ..Says::at_once("first")
        });
        window.project.jobs.ask(Says::<IN_TURN>::at_once("second"));
        begun(&mut runner, &mut window);
        assert!(got.recv_timeout(Duration::from_millis(50)).is_err());
        go.send(()).unwrap();
        for _ in 0..2 {
            window.answer(got.recv_timeout(WAIT).unwrap());
        }
        assert_eq!(said(&window), ["first", "second"]);
    }

    #[test]
    fn a_kind_forgotten_is_not_begun_and_not_heard_and_may_be_asked_for_again() {
        let mut window = window();
        window.project.jobs.ask(Says::<IN_TURN>::at_once("waiting"));
        let begun = window.project.jobs.asked();
        window.project.jobs.ask(Says::<IN_TURN>::at_once("never"));
        window.project.jobs.forget::<Says<IN_TURN>>();
        assert!(window.project.jobs.asked.is_empty());
        window.answer(Answer::of::<Says<IN_TURN>>(begun[0].serial, Ok("waiting")));
        assert!(said(&window).is_empty());
        window.project.jobs.ask(Says::<IN_TURN>::at_once("again"));
        window.work();
        assert_eq!(said(&window), ["again"]);
    }

    #[test]
    fn a_job_that_panics_says_so_and_the_next_of_its_kind_is_done() {
        fn after_a_panic<const ORDER: u8>() {
            let (mut runner, got) = runner();
            let mut window = window();
            window.project.jobs.ask(Says::<ORDER> {
                panics: true,
                ..Says::at_once("it went wrong")
            });
            begun(&mut runner, &mut window);
            window.answer(got.recv_timeout(WAIT).unwrap());
            window.project.jobs.ask(Says::<ORDER>::at_once("well"));
            begun(&mut runner, &mut window);
            window.answer(got.recv_timeout(WAIT).unwrap());
            let said = said(&window);
            assert!(said[0].contains("it went wrong"), "{said:?}");
            assert_eq!(said[1], "well");
        }
        after_a_panic::<NEWEST>();
        after_a_panic::<AT_ONCE>();
        after_a_panic::<IN_TURN>();
    }

    #[test]
    fn closing_waits_for_no_job_on_a_thread_of_its_own() {
        fn closed<const ORDER: u8>() {
            let (mut runner, _got) = runner();
            let mut window = window();
            // Not let until this is over.
            let (_go, after) = mpsc::channel();
            window.project.jobs.ask(Says::<ORDER> {
                after: Some(after),
                ..Says::at_once("late")
            });
            begun(&mut runner, &mut window);
            let began = Instant::now();
            drop(runner);
            assert!(began.elapsed() < WAIT / 2);
        }
        closed::<NEWEST>();
        closed::<AT_ONCE>();
    }

    /// Gives until nothing more is wanted.
    struct Endless;

    impl Job for Endless {
        const NAME: &'static str = "endless";
        const ORDER: Order = Order::InTurn;
        type Made = ();

        fn work(self, to: &mut To<'_, Self>) {
            while to.give(()) {
                thread::sleep(Duration::from_millis(1));
            }
        }

        fn take(_: &mut Window, _: Result<(), Panicked>) {}
    }

    #[test]
    fn closing_finishes_the_jobs_done_in_turn_and_tells_a_long_one_to_stop() {
        let (mut runner, got) = runner();
        let mut window = window();
        window.project.jobs.ask(Endless);
        window.project.jobs.ask(Says::<IN_TURN>::at_once("first"));
        window.project.jobs.ask(Says::<IN_TURN>::at_once("second"));
        begun(&mut runner, &mut window);
        window.answer(got.recv_timeout(WAIT).unwrap());
        let began = Instant::now();
        drop(runner);
        assert!(began.elapsed() < WAIT / 2);
        got.try_iter().for_each(|answer| window.answer(answer));
        assert_eq!(said(&window), ["first", "second"]);
    }
}
