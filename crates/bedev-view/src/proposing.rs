//! Runs proposed for the project, from the user's library, looked over
//! before any goes in. `bedev_project::propose` plans what it proposes,
//! which takes seconds, so it is asked for on a thread of its own and the
//! window draws while it works. What comes is shown in the place of the
//! properties: the tools to add, the runs to add by their setups, each to
//! keep or drop with what the core notes it leaves standing over its own
//! surface under it, and what was left out, with why. Nothing is written until
//! `apply`, which puts in the runs kept and the tools they use as one
//! change, undone as any other. A proposal being looked over is how the
//! window looks at a change it may make, and none of it is the project's.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bedev_project::{
    propose_noted, Asked, Left, Library, Line, Noted, Project, ProjectError, Proposal,
    ProposeError, ProposedRun, Scope, Skip, Skipped,
};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, opaque, row, scrollable, space, text};
use iced::{Center, Element, Fill, Font};

use crate::caught::Panicked;
use crate::edit::Change;
use crate::jobs::{Job, Order, To};
use crate::kit::small;
use crate::kit::STATUS;
use crate::library::{self, Kept};
use crate::misfit::Misfit;
use crate::outline::{self, Entry};
use crate::panes::Kind;
use crate::program::{self, NoProgram};
use crate::words;
use crate::{facts, report, Message, Mode, Window};

/// Why nothing can be proposed yet, and what to do about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cannot {
    /// The project names no machine.
    NoMachine,
    /// The library has not been read yet.
    Reading,
    /// The system names no place for the library.
    NoPlace,
    /// There is no library at its place yet.
    NoLibrary(PathBuf),
    /// The library does not read: why.
    Unread(String),
    /// The library keeps no tools.
    NoTools,
}

impl fmt::Display for Cannot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Cannot::NoMachine => write!(
                f,
                "the project names no machine: put a `machine` line in with `add`, where the \
                 library's machines are offered"
            ),
            Cannot::Reading => write!(f, "the library is still being read"),
            Cannot::NoPlace => write!(
                f,
                "the system names no place for the library: give one with BEDEV_LIBRARY"
            ),
            Cannot::NoLibrary(place) => write!(
                f,
                "there is no library yet at {}: save a tool to it from a tool's properties \
                 with `save to library`",
                place.display()
            ),
            Cannot::Unread(why) => write!(f, "{why}"),
            Cannot::NoTools => write!(
                f,
                "the library keeps no tools: save one to it from a tool's properties with \
                 `save to library`"
            ),
        }
    }
}

/// Proposes runs.
#[derive(Debug, Clone)]
pub struct Proposes {
    /// The project's text.
    pub text: String,
    /// The project's file, beside which its machine's file is.
    pub file: PathBuf,
    pub library: Library,
    pub asked: Asked,
}

/// Why nothing was proposed.
#[derive(Debug)]
pub enum Unproposed {
    /// The project's text does not read.
    Read(ProjectError),
    /// The machine the project names could not be read.
    Machine(NoProgram),
    /// The core proposed nothing.
    Propose(ProposeError),
    /// What was proposing panicked.
    Panicked(crate::caught::Panicked),
}

impl fmt::Display for Unproposed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unproposed::Read(e) => write!(f, "{e}"),
            Unproposed::Machine(e) => write!(f, "{e}"),
            Unproposed::Propose(e) => write!(f, "{e}"),
            Unproposed::Panicked(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Unproposed {}

/// What was proposed, and which of its tools each run is cut with.
#[derive(Debug)]
pub struct Drafted {
    pub proposal: Proposal,
    /// What the core notes a `Pocket` or `Side` run proposed leaves
    /// standing over its own surface, each with its run's place among
    /// the proposal's.
    pub left: Vec<Left>,
    /// For each run, the tools of the proposal it needs: none when it is
    /// cut with one of the project's own.
    pub uses: Vec<Vec<usize>>,
    /// For each of what was left out, the tool that does not fit it, made
    /// to be drawn, where the core says one does not.
    pub misfits: Vec<Option<Arc<Misfit>>>,
    /// How long it took.
    pub took: Duration,
}

/// What came of a proposal asked for.
pub type Came = Result<Arc<Drafted>, Arc<Unproposed>>;

/// Proposes what a job asks, off the thread that draws: the machine is
/// read from beside the project's file, and runs are proposed, with what
/// each pocket and side of them leaves standing noted.
pub fn draft(job: &Proposes) -> Came {
    let began = Instant::now();
    let project = Project::read(&job.text).map_err(|e| Arc::new(Unproposed::Read(e)))?;
    let machine =
        program::load_machine(&job.file, &project).map_err(|e| Arc::new(Unproposed::Machine(e)))?;
    let Noted { proposal, left } = propose_noted(&job.text, &machine, &job.library, &job.asked)
        .map_err(|e| Arc::new(Unproposed::Propose(e)))?;
    let uses = uses(&proposal);
    let misfits = proposal.skipped.iter();
    let misfits = misfits.map(|skipped| Misfit::of(skipped, &project, &job.library));
    let misfits = misfits.collect();
    Ok(Arc::new(Drafted {
        proposal,
        left,
        uses,
        misfits,
        took: began.elapsed(),
    }))
}

impl Job for Proposes {
    const NAME: &'static str = "proposed";
    const ORDER: Order = Order::Newest;
    type Made = Came;

    fn work(self, to: &mut To<'_, Self>) {
        to.give(draft(&self));
    }

    fn take(window: &mut Window, made: Result<Came, Panicked>) {
        window.proposed(made.unwrap_or_else(|e| Err(Arc::new(Unproposed::Panicked(e)))));
    }
}

/// For each run of a proposal, which of its tools it needs: the one that
/// is given the name the run is cut with, and none where that is one of
/// the project's own.
fn uses(proposal: &Proposal) -> Vec<Vec<usize>> {
    let named = |run: &ProposedRun| {
        let mut tools = proposal.tools.iter();
        tools.position(|tool| library::given_name(tool) == run.tool)
    };
    let needs = |run: &ProposedRun| named(run).into_iter().collect();
    proposal.runs.iter().map(needs).collect()
}

/// What a proposal puts in once looked over: the tools and the runs kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    pub tools: Vec<String>,
    pub runs: Vec<ProposedRun>,
}

// What a proposal holds is text and names, which are equal or not.
impl Eq for Applied {}

impl Applied {
    /// The text with these put in, as `Proposal::applied` puts them.
    pub fn text(&self, base: &str) -> Result<String, bedev_project::EditError> {
        let proposal = Proposal {
            tools: self.tools.clone(),
            runs: self.runs.clone(),
            skipped: Vec::new(),
        };
        proposal.applied(base)
    }
}

/// A proposal that came, as it is looked over.
#[derive(Debug, Clone)]
pub struct Review {
    pub drafted: Arc<Drafted>,
    /// For each run, whether it is kept.
    pub kept: Vec<bool>,
    /// The run whose targets are lit, if one is.
    pub lit: Option<usize>,
}

impl Review {
    fn of(drafted: Arc<Drafted>) -> Self {
        Self {
            kept: vec![true; drafted.proposal.runs.len()],
            drafted,
            lit: None,
        }
    }

    /// Whether the proposal's tool at `at` is used by a run kept.
    pub fn used(&self, at: usize) -> bool {
        let uses = self.drafted.uses.iter().zip(&self.kept);
        uses.filter(|(_, kept)| **kept)
            .any(|(uses, _)| uses.contains(&at))
    }

    /// What the core notes the run at `at` leaves standing over its own
    /// surface.
    pub fn left_by(&self, at: usize) -> impl Iterator<Item = &Left> {
        self.drafted.left.iter().filter(move |left| left.run == at)
    }

    /// What the runs kept leave standing, in the proposal's order.
    pub fn left_by_kept(&self) -> impl Iterator<Item = &Left> {
        let kept = |left: &&Left| self.kept.get(left.run).copied().unwrap_or(false);
        self.drafted.left.iter().filter(kept)
    }

    /// What `apply` puts in: the runs kept, and the tools they use, each
    /// in the proposal's order.
    pub fn applied(&self) -> Applied {
        let proposal = &self.drafted.proposal;
        let tools = (0..proposal.tools.len()).filter(|at| self.used(*at));
        let runs = proposal.runs.iter().zip(&self.kept);
        Applied {
            tools: tools.map(|at| proposal.tools[at].clone()).collect(),
            runs: runs
                .filter(|(_, kept)| **kept)
                .map(|(run, _)| run.clone())
                .collect(),
        }
    }
}

/// Where a proposal stands.
#[derive(Debug, Clone)]
pub enum State {
    /// Nothing can be proposed yet, as [`Window::cannot`] says.
    Cannot,
    /// It is being proposed, since then.
    Asked { since: Instant },
    /// It came, and is looked over.
    Came(Review),
    /// Nothing was proposed.
    Failed(Arc<Unproposed>),
}

/// Runs asked to be proposed, and what came.
#[derive(Debug, Clone)]
pub struct Proposing {
    pub scope: Scope,
    /// The material the presets are for, if one is asked.
    pub material: Option<String>,
    /// The project's text it is proposed for.
    pub text: String,
    pub state: State,
    /// Why `apply` was refused, if it was.
    pub refused: Option<String>,
    /// True from when `apply` is asked until it is done.
    pub applying: bool,
}

/// What is asked of a proposal.
#[derive(Debug, Clone)]
pub enum Act {
    /// Propose runs for this.
    Ask(Scope),
    /// Propose again, for this material, or for none.
    Material(Option<String>),
    /// Propose again for the text as it now is.
    Again,
    /// Keep the run at this place, or drop it.
    Keep(usize),
    /// Light the targets of the run at this place.
    Look(usize),
    /// Choose what was left out at this place.
    Skipped(usize),
    /// Put in the runs kept.
    Apply,
    /// Drop what is proposed, or being proposed.
    Cancel,
    /// Stop saying what was put in.
    Dismiss,
}

/// What `apply` put into a text, kept until that text is planned.
#[derive(Debug, Clone, PartialEq)]
pub struct Landing {
    /// The text they were put into, as it was written.
    pub text: String,
    /// The statements of the runs put in.
    pub runs: Vec<String>,
    /// How many tools were put in with them.
    pub tools: usize,
    /// How many runs proposed were dropped before `apply`.
    pub dropped: usize,
    /// What was left out, by its name, and why in the core's words.
    pub left: Vec<(String, String)>,
    /// What the runs put in leave standing over their own surfaces, each
    /// in the core's sentence for it.
    pub leaves: Vec<String>,
}

/// How many of what was left out are said by name with why.
const LEFT_SAID: usize = 3;

/// The most width what is said of what was put in is given.
const LANDED: f32 = 560.0;

/// What is said of what `apply` put in, in one line: the runs and tools,
/// how long the core says the runs take, what was left out and why, and
/// what the runs put in leave standing.
pub fn landed_said(landing: &Landing, runs: usize, time: Option<&bedev_project::Time>) -> String {
    let mut said = words::proposing::added(
        &(facts::counted(runs, words::proposing::RUN, words::proposing::RUNS)),
    );
    if landing.tools > 0 {
        said += &words::proposing::and_tools(
            &(facts::counted(
                landing.tools,
                words::proposing::TOOL,
                words::proposing::TOOLS,
            )),
        );
    }
    if let Some(time) = time {
        said += &format!(": {}: {}", time.whole_said(), time.parts_said());
    }
    if landing.dropped > 0 {
        let dropped = facts::counted(
            landing.dropped,
            words::proposing::RUN,
            words::proposing::RUNS,
        );
        said += &words::proposing::proposed_dropped(&dropped);
    }
    if landing.left.is_empty() {
        said += words::proposing::NOTHING_LEFT_OUT;
    } else {
        let whys = landing.left.iter().take(LEFT_SAID);
        let whys: Vec<String> = whys.map(|(name, why)| format!("{name}: {why}")).collect();
        said += &words::proposing::left_out(&(whys.join("; ")));
        if let Some(more) = landing.left.len().checked_sub(LEFT_SAID).filter(|m| *m > 0) {
            said += &words::proposing::and_more(&more);
        }
    }
    // What a run put in leaves standing is said as the core notes it.
    for leaves in landing.leaves.iter().take(LEFT_SAID) {
        said += &format!("; {leaves}");
    }
    if let Some(more) = landing
        .leaves
        .len()
        .checked_sub(LEFT_SAID)
        .filter(|m| *m > 0)
    {
        said += &words::proposing::and_more_rest_material(&more);
    }
    said
}

/// The materials the library's presets are for, in the order they are
/// first named.
pub fn materials(library: &Library) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for preset in &library.presets {
        if let Some(material) = &preset.material {
            if !found.contains(material) {
                found.push(material.clone());
            }
        }
    }
    found
}

/// What a scope is said as.
pub fn scope_said(scope: &Scope) -> String {
    match scope {
        Scope::Project => words::proposing::THE_WHOLE_PROJECT.to_string(),
        Scope::Setup(name) => format!("{} {name}", Line::Setup.word()),
        Scope::Named(names) => report::listed(names),
    }
}

/// Why something was left out, in the core's sentence for it.
pub fn why(skip: &Skip) -> String {
    skip.to_string()
}

/// What a tool statement says after the name it gives the tool: its kind
/// and its fields.
fn tool_said(statement: &str) -> &str {
    let name = library::given_name(statement);
    let after = statement
        .split_once(name)
        .map_or(statement, |(_, after)| after);
    after.trim_start()
}

/// The statement of a surface by its name, or of a hole's curve.
fn named(entries: &[Entry], name: &str, lines: &[Line]) -> Option<usize> {
    entries
        .iter()
        .position(|e| lines.contains(&e.placed.line) && e.placed.name.as_deref() == Some(name))
}

/// The scope that proposes for the statements `chosen` of `entries`, when
/// each is a surface or a hole.
pub fn named_scope(chosen: &[usize], entries: &[Entry]) -> Option<Scope> {
    let names: Option<Vec<String>> = chosen
        .iter()
        .map(|at| {
            let entry = entries.get(*at)?;
            let target = entry.placed.line == Line::Surface
                || (entry.placed.line == Line::Curve && entry.told.is_hole());
            entry.placed.name.clone().filter(|_| target)
        })
        .collect();
    names.filter(|names| !names.is_empty()).map(Scope::Named)
}

impl Window {
    /// Why nothing can be proposed for the project shown yet, if so.
    pub(crate) fn cannot(&self) -> Option<Cannot> {
        if self.project()?.machine.is_none() {
            return Some(Cannot::NoMachine);
        }
        let Some(kept) = self.project.kept.as_deref() else {
            return Some(match bedev_project::library_place() {
                Some(_) => Cannot::Reading,
                None => Cannot::NoPlace,
            });
        };
        if let Some(fault) = kept.fault() {
            return Some(Cannot::Unread(fault));
        }
        match kept.library() {
            None => Some(Cannot::NoLibrary(kept.place.clone())),
            Some(library) if library.tools.is_empty() => Some(Cannot::NoTools),
            Some(_) => None,
        }
    }

    /// Asks for runs to be proposed for `scope`, with presets for
    /// `material`, of the text the file holds, or says why none can be.
    fn ask_proposal(&mut self, scope: Scope, material: Option<String>) {
        self.looking.looked = None;
        let Some(text) = self.held().map(str::to_string) else {
            return;
        };
        let file = self.part().map(|part| PathBuf::from(&part.name));
        let library = self
            .project
            .kept
            .as_deref()
            .and_then(Kept::library)
            .cloned();
        let proposes = match (self.cannot(), file, library) {
            (Some(_), ..) => None,
            (None, Some(file), Some(library)) => Some(Proposes {
                text: text.clone(),
                file,
                library,
                asked: Asked {
                    scope: scope.clone(),
                    material: material.clone(),
                },
            }),
            _ => return,
        };
        // What was on is ended before this is asked for: a proposal
        // asked for before it is wanted no longer, and this one is.
        self.end_mode();
        let state = match proposes {
            Some(proposes) => {
                self.project.jobs.ask(proposes);
                State::Asked {
                    since: self.frame.last,
                }
            }
            None => State::Cannot,
        };
        self.project.edits.editing = None;
        self.mode = Mode::Proposing(Proposing {
            scope,
            material,
            text,
            state,
            refused: None,
            applying: false,
        });
        self.update(Message::Front(Kind::Properties));
    }

    /// Takes in a proposal that came. One that was dropped is nothing.
    fn proposed(&mut self, came: Came) {
        let Some(proposing) = self.mode.proposing_mut() else {
            return;
        };
        if !matches!(proposing.state, State::Asked { .. }) {
            return;
        }
        if let Ok(drafted) = &came {
            crate::printed::print(format!(
                "proposed: {} tools, {} runs, {} left out, in {:.1} s",
                drafted.proposal.tools.len(),
                drafted.proposal.runs.len(),
                drafted.proposal.skipped.len(),
                drafted.took.as_secs_f64()
            ));
        }
        proposing.state = match came {
            Ok(drafted) => State::Came(Review::of(drafted)),
            Err(why) => State::Failed(why),
        };
    }

    /// The statements of the targets of a proposed run, as the outline
    /// lists them.
    fn targets(&self, run: &ProposedRun) -> Vec<usize> {
        let entries = self.entries();
        run.surfaces
            .iter()
            .filter_map(|name| named(entries, name, &[Line::Surface]))
            .collect()
    }

    pub(crate) fn propose(&mut self, act: Act) {
        match act {
            Act::Ask(scope) => {
                let material = self.mode.proposing().and_then(|p| p.material.clone());
                self.ask_proposal(scope, material);
            }
            Act::Material(material) => {
                if let Some(scope) = self.mode.proposing().map(|p| p.scope.clone()) {
                    self.ask_proposal(scope, material);
                }
            }
            Act::Again => {
                if let Some(p) = self.mode.proposing() {
                    let (scope, material) = (p.scope.clone(), p.material.clone());
                    self.ask_proposal(scope, material);
                }
            }
            Act::Keep(at) => {
                if let Some(review) = self.review_mut() {
                    if let Some(kept) = review.kept.get_mut(at) {
                        *kept = !*kept;
                    }
                }
            }
            Act::Look(at) => {
                let Some(review) = self.review_mut() else {
                    return;
                };
                let Some(run) = review.drafted.proposal.runs.get(at).cloned() else {
                    return;
                };
                review.lit = Some(at);
                let targets = self.targets(&run);
                self.choose_all(&targets);
            }
            Act::Skipped(at) => {
                let Some(review) = self.review_mut() else {
                    return;
                };
                review.lit = None;
                let skipped = review.drafted.proposal.skipped.get(at).cloned();
                let misfit = review.drafted.misfits.get(at).cloned().flatten();
                let Some(skipped) = skipped else {
                    return;
                };
                let entries = self.entries();
                let statement = named(entries, &skipped.name, &[Line::Surface, Line::Curve]);
                if let Some(statement) = statement {
                    self.choose(statement);
                }
                self.look_why(at, statement, &skipped, misfit);
            }
            Act::Apply => {
                let Some(proposing) = self.mode.proposing() else {
                    return;
                };
                // A proposal is put into the text it was made for, and
                // nothing is put in while another change is being made.
                let State::Came(review) = &proposing.state else {
                    return;
                };
                if self.held() != Some(proposing.text.as_str()) {
                    return;
                }
                let applied = review.applied();
                if applied.runs.is_empty() {
                    return;
                }
                let base = proposing.text.clone();
                self.ask(Some(base), Change::Propose(applied));
                if let Some(proposing) = self.mode.proposing_mut() {
                    proposing.applying = true;
                    proposing.refused = None;
                }
            }
            Act::Cancel => {
                if self.mode.proposing().is_some() {
                    self.end_mode();
                }
            }
            Act::Dismiss => self.project.landed = None,
        }
    }

    /// What `apply` puts into the text it writes as `text`, with what the
    /// proposal looked over left out.
    pub(crate) fn landing_of(&self, applied: &Applied, text: &str) -> Landing {
        let review = match self.mode.proposing().map(|p| &p.state) {
            Some(State::Came(review)) => Some(review),
            _ => None,
        };
        let proposal = review.map(|review| &review.drafted.proposal);
        let left = |skipped: &Skipped| (skipped.name.clone(), why(&skipped.why));
        let leaves = review.map_or_else(Vec::new, |review| {
            let kept = review.left_by_kept();
            kept.map(Left::to_string).collect()
        });
        Landing {
            text: text.to_string(),
            runs: applied.runs.iter().map(|run| run.text.clone()).collect(),
            tools: applied.tools.len(),
            dropped: proposal.map_or(0, |p| p.runs.len().saturating_sub(applied.runs.len())),
            left: proposal.map_or_else(Vec::new, |p| p.skipped.iter().map(left).collect()),
            leaves,
        }
    }

    /// Looks at what `apply` put in, now that `part` is its text planned:
    /// the first of the runs put in is chosen, so that its path and what
    /// plays it are shown, and what was put in is said in one line. A
    /// part of another text is not what was put in.
    pub(crate) fn land(&mut self, part: &crate::part::Part, landing: &Landing) {
        if part.text.text() != landing.text {
            return;
        }
        // A run put in stands as its statement was written.
        let written = |entry: &Entry| {
            let lines = (entry.placed.first..=entry.placed.last).filter_map(|n| part.text.line(n));
            lines.collect::<Vec<_>>().join("\n")
        };
        let put_in = |entry: &Entry| {
            let written = written(entry);
            landing.runs.iter().any(|run| run.trim() == written.trim())
        };
        let runs = part.outline.iter().enumerate();
        let runs = runs.filter(|(_, entry)| entry.placed.line == Line::Run && put_in(entry));
        let runs: Vec<(usize, usize)> = runs.map(|(at, entry)| (at, entry.placed.index)).collect();
        let Some((first, _)) = runs.first().copied() else {
            return;
        };
        self.looking.chosen = Some(first);
        self.looking.also.clear();
        if let Some(stage) = part.outline[first].stage {
            self.looking.stage = stage;
        }
        if self.looking.properties_auto_hidden {
            self.bring_front(Kind::Properties);
        }
        // How long they take is the core's sum of what it says each
        // takes, where the project has a program.
        let times = part.program.as_ref().ok().and_then(|program| {
            let times = runs.iter().map(|(_, run)| program.time_of(*run).copied());
            times.collect::<Option<Vec<_>>>()
        });
        let time = times.map(|times| bedev_project::Time::of(&times));
        let said = landed_said(landing, runs.len(), time.as_ref());
        crate::printed::print(format!("applied: {said}"));
        self.project.landed = Some((landing.text.clone(), said));
    }

    /// What is said of what `apply` put in, over the top of the 3D view,
    /// with what stops saying it.
    pub(crate) fn landed_view(&self) -> Option<Element<'_, Message>> {
        let palette = self.looking.palette;
        let (_, landed) = self.project.landed.as_ref()?;
        let dismiss = button(
            text(words::proposing::DISMISS)
                .size(STATUS)
                .wrapping(Wrapping::None),
        )
        .on_press(Message::Propose(Act::Dismiss))
        .padding([1, 8])
        .style(move |_, status| palette.small(true, status));
        let line = row![
            text(landed.clone())
                .size(STATUS)
                .color(palette.text)
                .width(Fill)
                .wrapping(Wrapping::WordOrGlyph),
            dismiss
        ]
        .spacing(10)
        .align_y(Center);
        Some(opaque(
            container(line)
                .padding([5, 10])
                .max_width(LANDED)
                .style(move |_| palette.overlay()),
        ))
    }

    /// True while what was asked to be proposed has yet to come: how
    /// long it has been waited for is said by the second.
    pub(crate) fn proposal_awaited(&self) -> bool {
        let proposing = self.mode.proposing();
        proposing.is_some_and(|proposing| matches!(proposing.state, State::Asked { .. }))
    }

    fn review_mut(&mut self) -> Option<&mut Review> {
        match &mut self.mode.proposing_mut()?.state {
            State::Came(review) => Some(review),
            _ => None,
        }
    }

    /// Takes in that `apply` was done: what is proposed is the project's
    /// now, or why it was not put in.
    pub(crate) fn applied(&mut self, refused: Option<String>) {
        match refused {
            None => {
                if self.mode.proposing().is_some() {
                    self.mode = Mode::Choosing;
                }
            }
            Some(why) => {
                if let Some(proposing) = self.mode.proposing_mut() {
                    proposing.applying = false;
                    proposing.refused = Some(why);
                }
            }
        }
    }

    /// The proposal being asked for or looked over, in the place of the
    /// properties.
    pub(crate) fn proposal_view<'a>(&'a self, proposing: &'a Proposing) -> Element<'a, Message> {
        let palette = self.looking.palette;
        let quiet = |said: String| {
            text(said)
                .color(palette.quiet)
                .wrapping(Wrapping::WordOrGlyph)
        };
        let fault = |said: String| {
            text(said)
                .color(palette.fault)
                .wrapping(Wrapping::WordOrGlyph)
        };
        let does = |said: &str, act: Option<Act>| {
            let can = act.is_some();
            button(small(said.to_string()))
                .on_press_maybe(act.map(Message::Propose))
                .padding([2, 8])
                .style(move |_, status| palette.small(can, status))
        };
        let mut rows = column![row![
            text(words::proposing::PROPOSE_RUNS)
                .color(palette.quiet)
                .width(crate::properties::NAMES)
                .wrapping(Wrapping::None),
            text(words::proposing::for_scope(&scope_said(&proposing.scope)))
                .font(crate::kit::STRONG)
                .wrapping(Wrapping::WordOrGlyph),
        ]
        .spacing(8)]
        .spacing(6);
        let library = self.project.kept.as_deref().and_then(Kept::library);
        let materials = library.map(materials).unwrap_or_default();
        let asking = matches!(proposing.state, State::Asked { .. });
        if !materials.is_empty() {
            let mut chips = row![].spacing(4);
            let offered = std::iter::once(None).chain(materials.into_iter().map(Some));
            for material in offered {
                let on = material == proposing.material;
                let said = material
                    .clone()
                    .unwrap_or_else(|| words::proposing::NONE.to_string());
                let act = (!on).then(|| Message::Propose(Act::Material(material)));
                chips = chips.push(
                    button(small(said))
                        .on_press_maybe(act)
                        .padding([1, 7])
                        .style(move |_, status| palette.switch(on, status)),
                );
            }
            rows = rows.push(
                row![
                    text(words::proposing::MATERIAL)
                        .color(palette.quiet)
                        .width(crate::properties::NAMES)
                        .wrapping(Wrapping::None),
                    chips.wrap().vertical_spacing(4),
                ]
                .spacing(crate::properties::BESIDE),
            );
        }
        let mut can_apply = None;
        match &proposing.state {
            // What was missing may have been put in since.
            State::Cannot => match self.cannot() {
                Some(cannot) => {
                    let machine = cannot == Cannot::NoMachine;
                    rows = rows.push(
                        text(words::proposing::cannot(&cannot)).wrapping(Wrapping::WordOrGlyph),
                    );
                    if machine {
                        let add = button(small(words::proposing::ADD.to_string()))
                            .on_press(Message::Add(crate::adding::Act::Open))
                            .padding([2, 8])
                            .style(move |_, status| palette.small(true, status));
                        rows = rows.push(add);
                    }
                }
                None => rows = rows.push(does(words::proposing::AGAIN, Some(Act::Again))),
            },
            State::Asked { since, .. } => {
                let seconds = self.frame.last.saturating_duration_since(*since).as_secs();
                rows = rows.push(
                    text(words::proposing::proposing_s(&seconds)).wrapping(Wrapping::WordOrGlyph),
                );
                rows = rows.push(quiet(
                    words::proposing::EACH_RUN_IS_PLANNED_BEFORE_IT.to_string(),
                ));
            }
            State::Failed(why) => {
                rows = rows.push(fault(why.to_string()));
            }
            State::Came(review) => {
                let stale = self.held() != Some(proposing.text.as_str());
                if stale {
                    rows = rows.push(
                        row![
                            quiet(words::proposing::CHANGED.to_string()),
                            does(words::proposing::AGAIN, Some(Act::Again))
                        ]
                        .spacing(8)
                        .align_y(Center),
                    );
                }
                rows = rows.push(self.reviewed(review, stale));
                let applied = review.applied();
                let free = !stale && !proposing.applying && !applied.runs.is_empty();
                can_apply = Some((free, applied.runs.len(), review.kept.len()));
            }
        }
        if let Some(why) = &proposing.refused {
            rows = rows.push(fault(why.clone()));
        }
        let contents = scrollable(rows)
            .id(crate::scrolled(Kind::Properties))
            .direction(scrollable::Direction::Vertical(outline::bar()))
            .style(move |_, status| palette.scroll(status))
            .width(Fill)
            .height(Fill);
        let mut foot = row![].spacing(4).align_y(Center);
        if let Some((free, kept, of)) = can_apply {
            foot = foot.push(does(words::proposing::APPLY, free.then_some(Act::Apply)));
            let said = words::proposing::kept_of(
                &kept,
                &(facts::counted(of, words::proposing::RUN, words::proposing::RUNS)),
            );
            foot = foot.push(does(words::proposing::CANCEL, Some(Act::Cancel)));
            foot = foot.push(small(said).color(palette.quiet));
        } else {
            foot = foot.push(does(words::proposing::CANCEL, Some(Act::Cancel)));
            if asking {
                foot = foot.push(
                    small(words::proposing::DROPS_WHAT_COMES.to_string()).color(palette.quiet),
                );
            }
        }
        column![contents, foot].spacing(8).into()
    }

    /// What came, to be looked over: the tools to add, the runs to add by
    /// their setups, and what was left out.
    fn reviewed<'a>(&'a self, review: &'a Review, stale: bool) -> Element<'a, Message> {
        let palette = self.looking.palette;
        let proposal = &review.drafted.proposal;
        let quiet = |said: String| {
            text(said)
                .size(STATUS)
                .color(palette.quiet)
                .wrapping(Wrapping::WordOrGlyph)
        };
        let mut rows = column![].spacing(5);
        if proposal.runs.is_empty() && proposal.skipped.is_empty() {
            rows = rows.push(quiet(words::proposing::NOTHING.to_string()));
        }
        if !proposal.tools.is_empty() {
            rows = rows.push(report::heading(words::proposing::TOOLS_TO_ADD, palette));
            for (at, tool) in proposal.tools.iter().enumerate() {
                let used = review.used(at);
                let mut line = row![text(library::given_name(tool).to_string())
                    .font(crate::kit::STRONG)
                    .color(if used { palette.text } else { palette.quiet })
                    .wrapping(Wrapping::None)]
                .spacing(8)
                .align_y(Center);
                line = line.push(
                    text(tool_said(tool).to_string())
                        .size(STATUS)
                        .font(Font::MONOSPACE)
                        .color(palette.quiet)
                        .width(Fill)
                        .wrapping(Wrapping::WordOrGlyph),
                );
                if !used {
                    line = line.push(
                        text(words::proposing::NO_RUN_KEPT_USES_IT)
                            .size(STATUS)
                            .color(palette.quiet)
                            .wrapping(Wrapping::None),
                    );
                }
                rows = rows.push(line);
            }
        }
        if !proposal.runs.is_empty() {
            rows = rows.push(space::vertical().height(4));
            rows = rows.push(report::heading(words::proposing::RUNS_TO_ADD, palette));
            let mut setup: Option<&str> = None;
            for (at, run) in proposal.runs.iter().enumerate() {
                if setup != Some(run.setup.as_str()) {
                    setup = Some(&run.setup);
                    rows = rows.push(
                        text(format!("{} {}", Line::Setup.word(), run.setup))
                            .size(STATUS)
                            .color(palette.quiet)
                            .wrapping(Wrapping::None),
                    );
                }
                rows = rows.push(self.proposed_run(review, at, run, stale));
            }
        }
        if !proposal.skipped.is_empty() {
            rows = rows.push(space::vertical().height(4));
            rows = rows.push(report::heading(words::proposing::LEFT_OUT, palette));
            for (at, skipped) in proposal.skipped.iter().enumerate() {
                rows = rows.push(self.left_out(at, skipped));
            }
        }
        rows.into()
    }

    /// A run proposed: what keeps or drops it, and what lights its
    /// targets, with its kind, its targets and its preset; under it what
    /// it leaves standing over its own surface; lit, its statement in
    /// full.
    fn proposed_run<'a>(
        &'a self,
        review: &'a Review,
        at: usize,
        run: &'a ProposedRun,
        stale: bool,
    ) -> Element<'a, Message> {
        let palette = self.looking.palette;
        let kept = review.kept.get(at).copied().unwrap_or(false);
        let lit = review.lit == Some(at);
        let mark = if kept {
            words::proposing::KEEP
        } else {
            words::proposing::DROPPED
        };
        let keeps = button(
            text(mark)
                .size(STATUS)
                .width(10)
                .align_x(Center)
                .wrapping(Wrapping::None),
        )
        .on_press_maybe((!stale).then_some(Message::Propose(Act::Keep(at))))
        .padding([2, 5])
        .style(move |_, status| palette.switch(kept, status));
        let colour = if kept { palette.text } else { palette.quiet };
        let line = row![
            text(run.kind).color(colour).wrapping(Wrapping::None),
            container(
                text(run.surfaces.join(" "))
                    .font(crate::kit::STRONG)
                    .color(colour)
                    .wrapping(Wrapping::None)
            )
            .width(Fill)
            .clip(true),
            text(run.preset.clone())
                .size(STATUS)
                .color(palette.quiet)
                .wrapping(Wrapping::None),
        ]
        .spacing(8)
        .align_y(Center);
        let looks = button(line)
            .on_press(Message::Propose(Act::Look(at)))
            .padding([3, 8])
            .width(Fill)
            .clip(true)
            .style(move |_, status| palette.outline_row(lit, status));
        let mut shown = column![row![keeps, looks].spacing(4).align_y(Center)].spacing(2);
        // What the run leaves standing over its own surface, as the core
        // notes it: pressed, the thickest place of it is marked.
        for left in review.left_by(at) {
            let at = left.standing.deepest.map(|deepest| deepest.at);
            let marked = at.is_some() && self.looking.marked == at;
            let note = row![
                text(words::proposing::LEAVES)
                    .size(STATUS)
                    .color(palette.quiet)
                    .wrapping(Wrapping::None),
                text(left.to_string())
                    .size(STATUS)
                    .color(colour)
                    .width(Fill)
                    .wrapping(Wrapping::WordOrGlyph),
            ]
            .spacing(6);
            let place = at.map(|at| Message::Mark(report::Mark::place(at)));
            shown = shown.push(
                container(
                    button(note)
                        .on_press_maybe(place)
                        .padding([2, 6])
                        .width(Fill)
                        .style(move |_, status| palette.place(marked, status)),
                )
                .padding([0, 26]),
            );
        }
        if lit {
            shown = shown.push(
                container(
                    text(run.text.clone())
                        .size(STATUS)
                        .font(Font::MONOSPACE)
                        .color(palette.quiet)
                        .wrapping(Wrapping::WordOrGlyph),
                )
                .padding([0, 26]),
            );
        }
        shown.into()
    }

    /// What was left out, by its name, with why: pressed, it is chosen,
    /// and where the reason is, or the whole of it, is looked at.
    fn left_out<'a>(&'a self, at: usize, skipped: &'a Skipped) -> Element<'a, Message> {
        let palette = self.looking.palette;
        let looked = self.looked() == Some(at);
        let line = column![
            text(skipped.name.clone())
                .font(crate::kit::STRONG)
                .wrapping(Wrapping::None),
            text(why(&skipped.why))
                .size(STATUS)
                .color(palette.quiet)
                .wrapping(Wrapping::WordOrGlyph),
        ]
        .spacing(1);
        button(line)
            .on_press(Message::Propose(Act::Skipped(at)))
            .padding([3, 8])
            .width(Fill)
            .style(move |_, status| palette.outline_row(looked, status))
            .into()
    }
}

#[cfg(test)]
pub(crate) mod tests;
