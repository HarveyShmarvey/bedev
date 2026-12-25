//! Where the time of the thread that draws goes, said when the environment
//! asks for it: each wait between two frames longer than it says, or than
//! `SLOW`, is printed with how long each part of the frame before it took,
//! and what the window was handed between the two.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The variable of the environment that, set, has the window say where the
/// time of its slow frames went: those that wait longer than the
/// milliseconds it holds, or than `SLOW` when it holds no number.
pub const ASKED: &str = "BEDEV_TIMING";

/// A wait between two frames longer than this is said, unless the
/// environment says otherwise.
const SLOW: Duration = Duration::from_millis(12);

/// True while the time is being said.
static ON: AtomicBool = AtomicBool::new(false);

/// The nanoseconds the 3D view has taken to make ready what it draws since
/// the frame began, which is part of rendering.
static SHAPES: AtomicU64 = AtomicU64::new(0);

/// The time the 3D view takes to make ready what it draws, from when this
/// is made until it is let go, while the time is being said.
pub(crate) struct Shapes(Option<Instant>);

impl Shapes {
    pub(crate) fn begin() -> Shapes {
        Shapes(ON.load(Ordering::Relaxed).then(Instant::now))
    }
}

impl Drop for Shapes {
    fn drop(&mut self) {
        if let Some(began) = self.0 {
            let nanos = u64::try_from(began.elapsed().as_nanos()).unwrap_or(u64::MAX);
            SHAPES.fetch_add(nanos, Ordering::Relaxed);
        }
    }
}

/// The parts of a frame, in the order they come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// The window told that a frame has come.
    Tick,
    /// The widgets built from the window's values.
    Build,
    /// What the window asked of the widgets done to them.
    Operate,
    /// The widgets told what happened.
    Widgets,
    /// The widgets drawn into the renderer's lists.
    Draw,
    /// What the widgets answered taken by the window.
    Messages,
    /// The next picture of the surface waited for.
    Acquire,
    /// The lists drawn into the picture and sent to the card.
    Render,
    /// The picture handed to the system to show.
    Present,
    /// What the window asked for handed to the threads that do it.
    After,
}

const PARTS: [Part; 10] = [
    Part::Tick,
    Part::Build,
    Part::Operate,
    Part::Widgets,
    Part::Draw,
    Part::Messages,
    Part::Acquire,
    Part::Render,
    Part::Present,
    Part::After,
];

impl Part {
    fn word(self) -> &'static str {
        match self {
            Part::Tick => "tick",
            Part::Build => "build",
            Part::Operate => "operate",
            Part::Widgets => "widgets",
            Part::Draw => "draw",
            Part::Messages => "messages",
            Part::Acquire => "acquire",
            Part::Render => "render",
            Part::Present => "present",
            Part::After => "after",
        }
    }
}

/// Where the time of the frames goes, while the environment asks.
pub(crate) struct Timing {
    /// A wait longer than this is said.
    slow: Duration,
    /// When the last frame began and ended.
    began: Instant,
    ended: Instant,
    /// When the part of the frame being timed began.
    mark: Instant,
    /// How long each part of the last frame took.
    parts: [Duration; PARTS.len()],
    /// How much of rendering the last frame the 3D view took.
    shapes: Duration,
    /// What the window was handed since the last frame ended, and how long
    /// it took to take each in.
    handed: Vec<(&'static str, Duration)>,
}

impl Timing {
    /// A timing, when the environment asks for one.
    pub(crate) fn asked() -> Option<Timing> {
        let asked = std::env::var(ASKED).ok()?;
        let slow = asked.trim().parse::<f64>().ok().filter(|ms| *ms >= 0.0);
        let now = Instant::now();
        ON.store(true, Ordering::Relaxed);
        Some(Timing {
            slow: slow.map_or(SLOW, |ms| Duration::from_secs_f64(ms / 1000.0)),
            began: now,
            ended: now,
            mark: now,
            parts: [Duration::ZERO; PARTS.len()],
            shapes: Duration::ZERO,
            handed: Vec::new(),
        })
    }

    /// A frame begins now. When the wait since the one before is long, says
    /// where its time went.
    pub(crate) fn begin(&mut self) {
        let now = Instant::now();
        let waited = now.duration_since(self.began);
        if waited > self.slow {
            self.say(waited, now);
        }
        self.handed.clear();
        self.parts = [Duration::ZERO; PARTS.len()];
        self.shapes = Duration::ZERO;
        (self.began, self.mark) = (now, now);
    }

    /// Counts the waits from `now` on, as the window counts its frames:
    /// the first frame, drawn before the window is shown, is no wait.
    pub(crate) fn count_from(&mut self, now: Instant) {
        (self.began, self.ended, self.mark) = (now, now, now);
        self.handed.clear();
    }

    /// A frame is asked for at `now`, after none was: the wait for it is
    /// counted from now, and no frame came before it whose parts could
    /// have made it long.
    pub(crate) fn woke(&mut self, now: Instant) {
        (self.began, self.ended) = (now, now);
        self.parts = [Duration::ZERO; PARTS.len()];
        self.shapes = Duration::ZERO;
        self.handed.clear();
    }

    /// The part of the frame being timed is over now.
    pub(crate) fn lap(&mut self, part: Part) {
        let now = Instant::now();
        if let Some(at) = PARTS.iter().position(|p| *p == part) {
            self.parts[at] += now.duration_since(self.mark);
        }
        self.mark = now;
    }

    /// The frame is over now.
    pub(crate) fn end(&mut self) {
        self.lap(Part::After);
        self.ended = self.mark;
        self.shapes = Duration::from_nanos(SHAPES.swap(0, Ordering::Relaxed));
    }

    /// The frame that is over is the last for now. When it was long in
    /// being shown, says where its time went: no frame comes after it to
    /// say so.
    pub(crate) fn rest(&mut self) {
        let took = self.ended.duration_since(self.began);
        if took > self.slow {
            self.say(took, self.ended);
        }
    }

    /// The window was handed `what` between frames, which took `took`.
    pub(crate) fn handed(&mut self, what: &'static str, took: Duration) {
        self.handed.push((what, took));
    }

    fn say(&self, waited: Duration, now: Instant) {
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let mut said = format!("slow: {:.1} ms;", ms(waited));
        for (part, took) in PARTS.iter().zip(self.parts) {
            if took >= Duration::from_micros(500) {
                said.push_str(&format!(" {} {:.1}", part.word(), ms(took)));
                if *part == Part::Render {
                    said.push_str(&format!(" (3D {:.1})", ms(self.shapes)));
                }
            }
        }
        said.push_str(&format!(
            "; between {:.1}",
            ms(now.duration_since(self.ended))
        ));
        for (what, took) in &self.handed {
            said.push_str(&format!(", {what} {:.1}", ms(*took)));
        }
        crate::printed::print(said);
    }
}
