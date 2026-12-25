//! What the outline and the properties say of a statement beyond what it
//! is written with: for a surface or a hole what `Project::surface_facts`
//! and `Project::hole_facts` tell of it and how many runs are pointed at
//! it, and for any statement the comment above it. It is told where the
//! project is read, off the thread that draws, once for each text.

use bedev_machine::Machine;
use bedev_project::{Bottom, Break, Cut, HoleFacts, Line, Project, SurfaceFacts, Thread, ToolSide};

use crate::outline::Entry;
use crate::words;

/// What can be told of a surface or a hole from the project's text.
#[derive(Debug, Clone, PartialEq)]
pub enum Facts {
    Surface(SurfaceFacts),
    Hole(HoleFacts),
}

impl Facts {
    /// The setups that reach it, by their place among the project's
    /// setups. Nothing where the project's machine was not read.
    pub fn setups(&self) -> Option<&[usize]> {
        match self {
            Facts::Surface(facts) => facts.setups.as_deref(),
            Facts::Hole(facts) => facts.setups.as_deref(),
        }
    }
}

/// What is told of one statement beyond what it is written with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Told {
    /// What can be told of it, for a surface or a hole.
    pub facts: Option<Facts>,
    /// How many runs are pointed at it, for what a run may be pointed at:
    /// a surface or a hole. Nothing for any other statement.
    pub runs: Option<usize>,
    /// The comment written just above it, a line to each line.
    pub comment: Vec<String>,
    /// The setup the first run pointed at it is cut in, by its place
    /// among the project's setups.
    pub cut_in: Option<usize>,
    /// For a fixture, the setup it is of, by its place among the
    /// project's setups.
    pub holds_in: Option<usize>,
    /// For a run, whether the setup it is cut in reaches all it is
    /// pointed at. Nothing for any other statement, and where which
    /// setups reach what is not known.
    pub reached: Option<bool>,
}

impl Told {
    /// True for a hole: a `Circle` that a run drills, or whose walls have
    /// the tool inside them.
    pub fn is_hole(&self) -> bool {
        matches!(self.facts, Some(Facts::Hole(_)))
    }

    /// The setup it stands by in the outline: the one the first run
    /// pointed at it is cut in, and with no run the first of those that
    /// reach it. `Some(None)` where no setup reaches it, and nothing where
    /// which reach it is not known.
    pub fn setup(&self) -> Option<Option<usize>> {
        let setups = self.facts.as_ref()?.setups()?;
        Some(self.cut_in.or(setups.first().copied()))
    }

    /// True for a surface or a hole that none of the project's setups is
    /// known to reach: a run pointed at it could not be written.
    pub fn unreached(&self) -> bool {
        let setups = self.facts.as_ref().and_then(Facts::setups);
        setups.is_some_and(<[usize]>::is_empty)
    }
}

/// Tells each of `entries`, the project's statements as the outline lists
/// them, what can be told of it. `machine` is the one the project names,
/// where it was read: without it, which setups reach what is not told.
/// A run in a setup that does not reach what it is pointed at cannot be
/// written, and is not counted among the runs that cut it.
pub fn tell(entries: &mut [Entry], project: &Project, machine: Option<&Machine>) {
    // The runs pointed at each surface or hole, with its place.
    let mut cut_by: Vec<(usize, Vec<usize>)> = Vec::new();
    // The runs pointed at a surface, or that drill a hole, by their places.
    let pointed = |at: &dyn Fn(&Cut) -> bool| -> Vec<usize> {
        let runs = project.runs.iter().enumerate();
        runs.filter(|(_, run)| at(&run.cut))
            .map(|(n, _)| n)
            .collect()
    };
    let drills = |curve: usize| move |cut: &Cut| cut.holes().contains(&curve);
    let cuts = |surface: usize| move |cut: &Cut| cut.surface() == Some(surface);
    for (at, entry) in entries.iter_mut().enumerate() {
        let placed = &entry.placed;
        let mut told = Told {
            comment: comment(project, at),
            ..Told::default()
        };
        let index = placed.index;
        let runs = match placed.line {
            Line::Surface => {
                told.facts = project
                    .surface_facts(index, machine)
                    .ok()
                    .map(Facts::Surface);
                // Walls on a hole are cut by what drills the hole too.
                let curve = project.surfaces.get(index).map(|s| s.curve);
                let (cuts, drills) = (cuts(index), curve.map(drills));
                Some(pointed(&|cut| cuts(cut) || drills.is_some_and(|d| d(cut))))
            }
            Line::Curve => {
                let hole = project.hole_facts(index, machine).ok();
                let drills = drills(index);
                let drilled = project.runs.iter().any(|run| drills(&run.cut));
                hole.filter(|hole| hole.walls.is_some() || drilled)
                    .map(|hole| {
                        let bores = hole.walls.map(cuts);
                        told.facts = Some(Facts::Hole(hole));
                        pointed(&|cut| drills(cut) || bores.is_some_and(|b| b(cut)))
                    })
            }
            Line::Fixture => {
                told.holds_in = project.fixture(index).map(|(setup, _)| setup);
                None
            }
            _ => None,
        };
        cut_by.extend(runs.map(|runs| (at, runs)));
        entry.told = told;
    }
    // Whether each run's setup reaches all it is pointed at: what is told
    // of each surface and hole says which setups reach it.
    let reach = |line: Line, index: usize| {
        let found = entries
            .iter()
            .find(|e| e.placed.line == line && e.placed.index == index);
        found?.told.facts.as_ref()?.setups()
    };
    let reached: Vec<Option<bool>> = project
        .runs
        .iter()
        .map(|run| {
            let surface = run.cut.surface().map(|at| (Line::Surface, at));
            let holes = run.cut.holes().iter().map(|&at| (Line::Curve, at));
            let mut all = true;
            for (line, at) in surface.into_iter().chain(holes) {
                all &= reach(line, at)?.contains(&run.setup);
            }
            Some(all)
        })
        .collect();
    let unreached = |run: &usize| reached.get(*run) == Some(&Some(false));
    for (at, runs) in cut_by {
        let cut: Vec<usize> = runs.into_iter().filter(|run| !unreached(run)).collect();
        let told = &mut entries[at].told;
        told.runs = Some(cut.len());
        told.cut_in = cut.first().map(|&run| project.runs[run].setup);
    }
    for entry in entries.iter_mut().filter(|e| e.placed.line == Line::Run) {
        entry.told.reached = reached.get(entry.placed.index).copied().flatten();
    }
}

/// The comment above the statement at this place among the project's
/// statements. A surface or a curve with none of its own has the one
/// above what it is made of: a surface its curve's, and a curve its
/// frame's, as an import writes a comment over the lines that say one
/// surface.
fn comment(project: &Project, at: usize) -> Vec<String> {
    let own = |at: Option<usize>| {
        let said = at.and_then(|at| project.comments.get(at));
        said.filter(|said| !said.is_empty()).cloned()
    };
    let placed = project.statements.get(at);
    let curve = |curve: usize| {
        let frame = project.curves.get(curve).map(|c| c.frame);
        own(project.statement(Line::Curve, curve))
            .or_else(|| own(frame.and_then(|frame| project.statement(Line::Frame, frame))))
    };
    let made = || match placed.map(|p| (p.line, p.index)) {
        Some((Line::Surface, index)) => curve(project.surfaces.get(index)?.curve),
        Some((Line::Curve, index)) => {
            let frame = project.curves.get(index)?.frame;
            own(project.statement(Line::Frame, frame))
        }
        _ => None,
    };
    own(Some(at)).or_else(made).unwrap_or_default()
}

/// A length as the window says it: in millimetres, to three places,
/// without the zeros at its end.
pub fn length(mm: f64) -> String {
    let said = format!("{mm:.3}");
    let said = said.trim_end_matches('0').trim_end_matches('.');
    match said {
        "-0" => "0".to_string(),
        said => said.to_string(),
    }
}

/// Counted, as it is said: `1 run`, `3 runs`.
pub fn counted(n: usize, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

/// The names of the setups at these places among the project's setups,
/// as `setups` lists them.
fn named(at: &[usize], setups: &[&str]) -> String {
    let names: Vec<String> = at
        .iter()
        .map(|&at| {
            setups
                .get(at)
                .map_or_else(|| at.to_string(), |s| s.to_string())
        })
        .collect();
    names.join(", ")
}

/// What the properties say of a statement over its fields: one name and
/// what goes by it to a row. `setups` names the project's setups in their
/// order. Nothing for a statement with nothing told.
pub fn said(told: &Told, setups: &[&str]) -> Vec<(&'static str, String)> {
    let mut rows = Vec::new();
    let reached = |at: Option<&[usize]>| match at {
        None => words::facts::NOT_KNOWN_WITHOUT_THE_PROJECTS_MACHINE.to_string(),
        Some([]) => words::facts::NO_SETUP.to_string(),
        Some(at) => named(at, setups),
    };
    let height = |low: f64, high: f64, below: f64| {
        let at = if (high - low).abs() < 1e-9 {
            words::facts::at_mm(&length(low))
        } else {
            words::facts::to_mm(&length(low), &length(high))
        };
        words::facts::below_the_blanks_top(&at, &length(below))
    };
    match &told.facts {
        Some(Facts::Surface(facts)) => {
            rows.push((words::facts::SETUPS, reached(facts.setups.as_deref())));
            let h = &facts.heights;
            rows.push((words::facts::HEIGHT, height(h.low, h.high, h.below_top)));
            let corners = &facts.corners;
            let sharp = (corners.sharp > 0).then(|| {
                counted(
                    corners.sharp,
                    words::facts::SHARP_INSIDE_CORNER,
                    words::facts::SHARP_INSIDE_CORNERS,
                )
            });
            let round = corners.radius.map(|r| {
                words::facts::smallest_inside_radius_a_tool_of(&length(r), &(length(2.0 * r)))
            });
            let corners = match (sharp, round) {
                (None, None) => words::facts::NO_INSIDE_CORNERS.to_string(),
                (Some(said), None) | (None, Some(said)) => said,
                (Some(sharp), Some(round)) => format!("{sharp}; {round}"),
            };
            rows.push((words::facts::CORNERS, corners));
            let chord = if facts.chord {
                words::facts::A_RUN_ROUND_IT_STATES_ONE
            } else {
                words::facts::NOT_STATED
            };
            rows.push((words::facts::TOLERANCE, chord.to_string()));
            if let Some(walls) = &facts.walls {
                let mut said = vec![match walls.side {
                    ToolSide::Inside => words::facts::TOOL_INSIDE.to_string(),
                    ToolSide::Outside => words::facts::TOOL_OUTSIDE.to_string(),
                }];
                match walls.broken {
                    Some(Break::Chamfer(width)) => said.push(words::facts::chamfer(&length(width))),
                    Some(Break::Round(radius)) => said.push(words::facts::rounded(&length(radius))),
                    None => {}
                }
                if let Some(foot) = walls.foot_round {
                    said.push(words::facts::foot_round(&length(foot)));
                }
                rows.push((words::facts::WALLS, said.join(", ")));
            }
            if facts.islands > 0 {
                rows.push((words::facts::ISLANDS, facts.islands.to_string()));
            }
        }
        Some(Facts::Hole(facts)) => {
            rows.push((words::facts::DIA, words::facts::dia_mm(&length(facts.dia))));
            if let Some(thread) = &facts.thread {
                rows.push((words::facts::THREAD, threaded(thread)));
            }
            let depth = match (facts.depth, facts.bottom) {
                (Some(depth), Some(bottom)) => {
                    let bottom = match bottom {
                        Bottom::Through => words::facts::THROUGH.to_string(),
                        Bottom::Point(angle) => words::facts::to_a_point_of(&length(angle)),
                        Bottom::Flat => words::facts::FLAT_BOTTOM.to_string(),
                    };
                    words::facts::depth_and_bottom(&length(depth), &bottom)
                }
                _ => words::facts::NO_WALLS.to_string(),
            };
            rows.push((words::facts::DEPTH, depth));
            let alike = match facts.alike.len() {
                0 => words::facts::NO_OTHER_HOLE.to_string(),
                n => words::facts::like_it(
                    &(counted(n, words::facts::OTHER_HOLE, words::facts::OTHER_HOLES)),
                ),
            };
            rows.push((words::facts::ALIKE, alike));
            rows.push((words::facts::SETUPS, reached(facts.setups.as_deref())));
            let h = &facts.heights;
            rows.push((words::facts::HEIGHT, height(h.low, h.high, h.below_top)));
        }
        None => {}
    }
    if !told.comment.is_empty() {
        rows.push((words::facts::COMMENT, told.comment.join("\n")));
    }
    rows
}

/// A hole's thread as its curve's `thread` is written, in millimetres:
/// its diameter, and how far it goes along the hole in one turn.
fn threaded(thread: &Thread) -> String {
    words::facts::thread_mm(&length(thread.dia), &length(thread.pitch))
}

/// What the properties say of several statements chosen at once, by
/// what is told of each: for holes their diameters and threads, and for
/// holes or surfaces the setups that reach every one of them. `setups`
/// names the project's setups in their order. Nothing when they are not
/// all holes or all surfaces.
pub fn said_of_all(told: &[&Told], setups: &[&str]) -> Vec<(&'static str, String)> {
    let facts: Option<Vec<&Facts>> = told.iter().map(|told| told.facts.as_ref()).collect();
    let Some(facts) = facts.filter(|facts| !facts.is_empty()) else {
        return Vec::new();
    };
    let holes: Option<Vec<&HoleFacts>> = facts
        .iter()
        .map(|facts| match facts {
            Facts::Hole(hole) => Some(hole),
            Facts::Surface(_) => None,
        })
        .collect();
    let surfaces = facts.iter().all(|facts| matches!(facts, Facts::Surface(_)));
    if holes.is_none() && !surfaces {
        return Vec::new();
    }
    let mut rows = Vec::new();
    if let Some(holes) = holes {
        let mut dias: Vec<String> = Vec::new();
        let mut sizes: Vec<f64> = holes.iter().map(|hole| hole.dia).collect();
        sizes.sort_by(f64::total_cmp);
        for dia in sizes {
            let said = length(dia);
            if !dias.contains(&said) {
                dias.push(said);
            }
        }
        rows.push((words::facts::DIA, words::facts::dias_mm(&(dias.join(", ")))));
        // Holes with no thread beside threaded ones are said to have none.
        let mut threads: Vec<String> = Vec::new();
        for hole in holes
            .iter()
            .filter(|_| holes.iter().any(|h| h.thread.is_some()))
        {
            let said = hole
                .thread
                .as_ref()
                .map_or(words::facts::NONE.to_string(), threaded);
            if !threads.contains(&said) {
                threads.push(said);
            }
        }
        if !threads.is_empty() {
            rows.push((words::facts::THREAD, threads.join(", ")));
        }
    }
    // The setups that reach the first and each of the rest.
    let reach: Option<Vec<&[usize]>> = facts.iter().map(|facts| facts.setups()).collect();
    let setups = match reach {
        None => words::facts::NOT_KNOWN_WITHOUT_THE_PROJECTS_MACHINE.to_string(),
        Some(reach) => {
            let all: Vec<usize> = reach[0]
                .iter()
                .copied()
                .filter(|setup| reach.iter().all(|each| each.contains(setup)))
                .collect();
            match &all[..] {
                [] => words::facts::NO_SETUP_REACHES_THEM_ALL.to_string(),
                all => named(all, setups),
            }
        }
    };
    rows.push((words::facts::SETUPS, setups));
    rows
}

/// The setup these stand by in the outline, by its place among the
/// project's setups, when they all stand by the same one.
pub fn shared_setup(told: &[&Told]) -> Option<usize> {
    let mut setups = told.iter().map(|told| told.setup().flatten());
    let first = setups.next()??;
    setups.all(|setup| setup == Some(first)).then_some(first)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::outline;

    const TEXT: &str = "units mm
machine \"m.machine\"
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=6)
tool T2 Drill(dia=5, point=118, flute_len=30)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
frame Low(origin=0 0 -5, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Low, 5 5, 55 5, 55 55, 5 55)
curve One Circle(frame=Deck, centre=15 15, dia=5)
curve Two Circle(frame=Deck, centre=45 15, dia=5)
curve Post Circle(frame=Low, centre=30 40, dia=8)
# The floor of the pocket
surface Floor Region(loop=Rim, less=Post)
surface Pocket Extrude(loop=Rim, low=0, high=5, side=inside)
surface OneWalls Extrude(loop=One, low=-8, high=0, side=inside)
surface TwoWalls Extrude(loop=Two, low=-8, high=0, side=inside)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=2, stepdown=5, chord=0.01,
           direction=climb, entry=plunge, feed=800, plunge=300, lift=5, spindle=3000,
           coolant=on)
run Drill(setup=Top, tool=T2, holes=One, depth=8, feed=100, lift=5, spindle=2000,
          coolant=on)
";

    fn told(text: &str) -> Vec<Entry> {
        let project = Project::read(text).unwrap();
        let mut entries = outline::unplanned(&project);
        tell(&mut entries, &project, None);
        entries
    }

    fn named<'a>(entries: &'a [Entry], name: &str) -> &'a Entry {
        let found = entries
            .iter()
            .find(|e| e.placed.name.as_deref() == Some(name));
        found.unwrap()
    }

    #[test]
    fn surfaces_and_holes_are_told_how_many_runs_cut_them_and_nothing_else_is() {
        let entries = told(TEXT);
        let runs = |name: &str| named(&entries, name).told.runs;
        assert_eq!(runs("Floor"), Some(1));
        assert_eq!(runs("Pocket"), Some(0));
        // A hole is cut by what drills it, and so are its walls.
        assert_eq!(runs("One"), Some(1));
        assert_eq!(runs("OneWalls"), Some(1));
        assert_eq!(runs("Two"), Some(0));
        assert_eq!(named(&entries, "Two").told.runs, Some(0));
        // A circle that is an island and no hole is no hole.
        assert_eq!(runs("Post"), None);
        assert!(!named(&entries, "Post").told.is_hole());
        assert!(named(&entries, "One").told.is_hole());
        assert_eq!(runs("Rim"), None);
        assert_eq!(runs("T1"), None);
        for entry in &entries {
            assert_eq!(entry.told.runs.is_some(), entry.told.facts.is_some());
        }
    }

    /// A machine of three slides, as its file says it.
    pub(crate) const MILL: &str = include_str!("../../bedev-oracle/cases/mill.machine");

    /// A part with a face on its underside, which of its two setups only
    /// the one turned over reaches on a machine of three slides, the one
    /// it names, and a run in the other setup pointed at it.
    pub(crate) const UNDERSIDE: &str = "units mm
machine \"mill.machine\"
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
setup Under(offset=G55, sits=0 0 0, x=1 0 0, z=0 0 -1)
frame High(origin=0 0 -2, normal=0 0 1, u=1 0 0)
curve Outer Loop(frame=High
    0 0
    60 0
    60 60
    0 60
)
surface Deck Region(loop=Outer)
frame Low(origin=0 0 -18, normal=0 0 -1, u=1 0 0)
curve Below Loop(frame=Low
    0 0
    60 0
    60 60
    0 60
)
surface Belly Region(loop=Below)
run Face(setup=Top, tool=T1, on=Deck, stepover=6.0, stepdown=5,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Face(setup=Top, tool=T1, on=Belly, stepover=6.0, stepdown=5,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    /// The statements of `text` told what is known of them on a machine
    /// of three slides.
    pub(crate) fn told_on_mill(text: &str) -> Vec<Entry> {
        let machine = bedev_project::machine(MILL).unwrap();
        let project = Project::read(text).unwrap_or_else(|e| panic!("{e}"));
        let mut entries = outline::unplanned(&project);
        tell(&mut entries, &project, Some(&machine));
        entries
    }

    #[test]
    fn a_run_in_a_setup_that_does_not_reach_is_told_so_and_cuts_nothing() {
        let text = UNDERSIDE;
        let entries = told_on_mill(text);
        let runs: Vec<&Entry> = entries
            .iter()
            .filter(|e| e.placed.line == Line::Run)
            .collect();
        assert_eq!(runs[0].told.reached, Some(true));
        assert_eq!(runs[1].told.reached, Some(false));
        // The run that cannot be written is not counted as having cut.
        assert_eq!(named(&entries, "Deck").told.runs, Some(1));
        assert_eq!(named(&entries, "Belly").told.runs, Some(0));
        assert_eq!(named(&entries, "Belly").told.cut_in, None);
        assert_eq!(named(&entries, "Belly").told.setup(), Some(Some(1)));

        // In the setup that reaches, it is.
        let turned = text.replace(
            "setup=Top, tool=T1, on=Belly",
            "setup=Under, tool=T1, on=Belly",
        );
        let entries = told_on_mill(&turned);
        assert_eq!(named(&entries, "Belly").told.runs, Some(1));
        assert_eq!(named(&entries, "Belly").told.cut_in, Some(1));
        // Without the machine which setups reach is not known, and every
        // run is counted.
        let entries = told(text);
        assert_eq!(named(&entries, "Belly").told.runs, Some(1));
        assert!(entries.iter().all(|e| e.told.reached.is_none()));
    }

    #[test]
    fn the_comment_above_a_statement_is_told_with_it() {
        let entries = told(TEXT);
        assert_eq!(
            named(&entries, "Floor").told.comment,
            ["The floor of the pocket"]
        );
        assert!(named(&entries, "Pocket").told.comment.is_empty());
        // One written over the lines that make a surface is the surface's.
        let made = TEXT.replace("frame Low(", "# F7: a floor\nframe Low(");
        let entries = told(&made);
        assert_eq!(named(&entries, "Rim").told.comment, ["F7: a floor"]);
        assert_eq!(named(&entries, "Pocket").told.comment, ["F7: a floor"]);
        assert_eq!(
            named(&entries, "Floor").told.comment,
            ["The floor of the pocket"]
        );
        assert!(named(&entries, "OneWalls").told.comment.is_empty());
        let said = said(&named(&entries, "Floor").told, &["Top"]);
        assert!(said.contains(&("comment", "The floor of the pocket".to_string())));
    }

    #[test]
    fn a_surface_says_where_it_stands_and_what_its_corners_ask_of_a_tool() {
        let entries = told(TEXT);
        let said = said(&named(&entries, "Floor").told, &["Top"]);
        let by = |name: &str| {
            let row = said.iter().find(|(n, _)| *n == name);
            row.map(|(_, said)| said.as_str())
        };
        // Without its machine read, which setups reach it is not known.
        assert_eq!(
            by("setups"),
            Some("not known without the project's machine")
        );
        assert_eq!(by("height"), Some("at -5 mm, 5 below the blank's top"));
        // The island is round, and the tool goes round it outside.
        assert_eq!(by("corners"), Some("4 sharp inside corners"));
        assert_eq!(by("tolerance"), Some("a run round it states one"));
        assert_eq!(by("islands"), Some("1"));
        assert_eq!(by("walls"), None);
        let walls = super::said(&named(&entries, "Pocket").told, &["Top"]);
        assert!(walls.contains(&("walls", "tool inside".to_string())));
        assert!(walls.contains(&("height", "-5 to 0 mm, 5 below the blank's top".to_string())));
        // Inside round walls the tool is no wider than they are.
        let bore = super::said(&named(&entries, "TwoWalls").told, &["Top"]);
        let round = "smallest inside radius 2.5: a tool of dia 5 or less fits";
        assert!(bore.contains(&("corners", round.to_string())), "{bore:?}");
    }

    #[test]
    fn a_hole_says_its_size_its_bottom_and_how_many_are_like_it() {
        let entries = told(TEXT);
        let said = said(&named(&entries, "One").told, &["Top"]);
        let by = |name: &str| {
            let row = said.iter().find(|(n, _)| *n == name);
            row.map(|(_, said)| said.as_str())
        };
        assert_eq!(by("dia"), Some("5 mm"));
        assert_eq!(by("depth"), Some("8 mm, flat bottom"));
        assert_eq!(by("alike"), Some("1 other hole like it"));
    }

    #[test]
    fn the_setups_that_reach_are_named_and_none_is_said() {
        let mut told = Told {
            facts: Some(Facts::Hole(HoleFacts {
                dia: 5.0,
                mouth: bedev_math::P3::new(0.0, 0.0, 0.0),
                walls: None,
                depth: None,
                bottom: None,
                thread: None,
                heights: bedev_project::Heights {
                    axis: bedev_math::V3::new(0.0, 0.0, 1.0),
                    low: 0.0,
                    high: 0.0,
                    top: 0.0,
                    below_top: 0.0,
                },
                setups: Some(vec![1, 0]),
                alike: Vec::new(),
            })),
            runs: Some(0),
            comment: Vec::new(),
            cut_in: None,
            holds_in: None,
            reached: None,
        };
        let setups = |told: &Told| said(told, &["Top", "Back"])[3].1.clone();
        assert_eq!(setups(&told), "Back, Top");
        assert_eq!(told.setup(), Some(Some(1)));
        // What is cut stands by the setup it is cut in.
        told.cut_in = Some(0);
        assert_eq!(told.setup(), Some(Some(0)));
        told.cut_in = None;
        if let Some(Facts::Hole(hole)) = &mut told.facts {
            hole.setups = Some(Vec::new());
        }
        assert_eq!(setups(&told), "no setup reaches it");
        assert_eq!(told.setup(), Some(None));
    }

    #[test]
    fn a_holes_thread_is_said_beside_its_diameter_for_one_hole_and_for_several() {
        let threaded = |one: &str, two: &str| {
            let text = TEXT
                .replace("centre=15 15, dia=5", &format!("centre=15 15, dia=5{one}"))
                .replace("centre=45 15, dia=5", &format!("centre=45 15, dia=5{two}"));
            let entries = told(&text);
            let (one, two) = (&named(&entries, "One").told, &named(&entries, "Two").told);
            let row = |rows: Vec<(&'static str, String)>| {
                let at = rows.iter().position(|(name, _)| *name == "thread")?;
                assert_eq!(rows[at - 1].0, "dia");
                Some(rows[at].1.clone())
            };
            (
                row(said(one, &["Top"])),
                row(said_of_all(&[one, two], &["Top"])),
            )
        };
        let six = ", thread=6 1";
        let says = |said: &str| Some(said.to_string());
        assert_eq!(threaded("", ""), (None, None));
        assert_eq!(threaded(six, six), (says("6 1 mm"), says("6 1 mm")));
        let both = threaded(six, ", thread=5.8 0.75");
        assert_eq!(both, (says("6 1 mm"), says("6 1 mm, 5.8 0.75 mm")));
        // One that states none is not passed over.
        assert_eq!(threaded("", six), (None, says("none, 6 1 mm")));
    }

    #[test]
    fn a_length_is_said_without_the_zeros_at_its_end() {
        assert_eq!(length(15.0), "15");
        assert_eq!(length(118.0725), "118.073");
        assert_eq!(length(0.5), "0.5");
        assert_eq!(length(-0.0001), "0");
        assert_eq!(length(-12.25), "-12.25");
    }
}
