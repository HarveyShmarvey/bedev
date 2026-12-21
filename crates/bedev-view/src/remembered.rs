//! What the window remembers from one run to the next of how it is looked
//! at: its look and how its panes are arranged. It is kept as a small text
//! among the user's own settings, never in the project.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use iced::widget::pane_grid::Axis;

use crate::clouds::Clouds;
use crate::look::Look;
use crate::palette::{Hex, Role};
use crate::panes::{Arrangement, Hidden, Kind, Tabs};
use crate::theme;
use crate::views::{self, Aim, Layers, Saved, DEFAULT_NUDGE, MAX_SAVED};

/// What is remembered.
#[derive(Debug, Clone, PartialEq)]
pub struct Remembered {
    pub look: Look,
    /// Which layers of the 3D view are shown.
    pub layers: Layers,
    /// Camera orbit nudge increment, in degrees.
    pub nudge: f32,
    /// Custom camera views named and saved by the user.
    pub saved_views: Vec<Saved>,
    /// Which non-view panes are hidden.
    pub hidden: Hidden,
    /// When true, Properties auto-collapses on empty-viewport click / Esc and
    /// re-opens when a statement is chosen.
    pub auto_properties: bool,
    /// How the panes of a window on a project are arranged. Nothing until
    /// one has been.
    pub arrangement: Option<Arrangement>,
    /// The projects last opened, the latest first, each by its whole
    /// path.
    pub recent: Vec<PathBuf>,
}

impl Default for Remembered {
    fn default() -> Self {
        Self {
            look: Look::default(),
            layers: Layers::default(),
            nudge: DEFAULT_NUDGE,
            saved_views: Vec::new(),
            hidden: Hidden::default(),
            auto_properties: true,
            arrangement: None,
            recent: Vec::new(),
        }
    }
}

/// How many of the projects last opened are remembered.
pub const RECENT: usize = 6;

/// Puts a project that was opened first among the ones last opened.
pub fn note(recent: &mut Vec<PathBuf>, opened: PathBuf) {
    recent.retain(|other| *other != opened);
    recent.insert(0, opened);
    recent.truncate(RECENT);
}

/// Why a text is not what a window remembered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    /// The line the fault is on, from one. The line after the last when
    /// the text ends too soon.
    pub line: usize,
    pub fault: Fault,
}

/// What is wrong with a line of what was remembered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// The line begins with a word no line begins with.
    Word,
    /// There is no theme by this name.
    Theme,
    /// There are no such clouds.
    Clouds,
    /// What is on or off is neither.
    Switch,
    /// There is no such role to give a colour.
    Role,
    /// The colour is not a `#` and six or eight hex digits.
    Colour,
    /// A divided place is divided neither side by side nor stacked.
    Axis,
    /// The share a half takes is no number.
    Share,
    /// There is no such kind of pane.
    Kind,
    /// Two tabs of one pane are in front.
    Front,
    /// The line has more on it, or less, than its word asks for.
    Length,
    /// The arrangement ends before every divided place has two halves, or
    /// goes on after.
    Halves,
    /// A place has no tab, or a kind of pane stands twice.
    Panes,
    /// A saved view does not give six finite numbers and a name.
    View,
    /// A camera nudge increment is not a positive angle up to 180 degrees.
    Nudge,
}

impl std::fmt::Display for Unread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self.fault {
            Fault::Word => "begins with a word no line begins with",
            Fault::Theme => "names a theme there is not",
            Fault::Clouds => "names clouds there are not",
            Fault::Switch => "says neither on nor off",
            Fault::Role => "gives a colour to a role there is not",
            Fault::Colour => "gives a colour that is not # and six or eight hex digits",
            Fault::Axis => "divides a place neither side-by-side nor stacked",
            Fault::Share => "gives a share that is no number",
            Fault::Kind => "names a kind of pane there is not",
            Fault::Front => "puts two tabs in front",
            Fault::Length => "has more or less on it than it should",
            Fault::Halves => "is where the arrangement has too few halves or too many",
            Fault::Panes => "is where a place has no tab or a kind of pane stands twice",
            Fault::View => "gives a saved view that is not six numbers and a name",
            Fault::Nudge => "gives a nudge that is not a positive angle up to 180 degrees",
        };
        write!(f, "line {} {what}", self.line)
    }
}

impl std::error::Error for Unread {}

fn switch(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}

fn axis(axis: Axis) -> &'static str {
    match axis {
        Axis::Vertical => "side-by-side",
        Axis::Horizontal => "stacked",
    }
}

/// The mark after the kind of pane whose tab is in front.
const FRONT: char = '*';

fn arrangement(out: &mut String, arrangement: &Arrangement) {
    match arrangement {
        Arrangement::Split {
            axis: way,
            ratio,
            a,
            b,
        } => {
            out.push_str(&format!("split {} {ratio:.4}\n", axis(*way)));
            self::arrangement(out, a);
            self::arrangement(out, b);
        }
        Arrangement::Tabs(tabs) => {
            out.push_str("tabs");
            for (at, kind) in tabs.kinds.iter().enumerate() {
                out.push(' ');
                out.push_str(kind.token());
                if at == tabs.front {
                    out.push(FRONT);
                }
            }
            out.push('\n');
        }
    }
}

/// The text that remembers this: a line for each thing, and then the
/// arrangement, each divided place before its two halves.
pub fn write(remembered: &Remembered) -> String {
    let look = &remembered.look;
    let layers = remembered.layers;
    let mut out = format!(
        "theme {}\nclouds {}\ndrifting {}\nstock {}\npath {}\ntool {}\ndrawing {}\nnudge {}\nauto-properties {}\n",
        look.theme().name,
        look.clouds.word(),
        switch(look.drifting),
        switch(layers.stock),
        switch(layers.path),
        switch(layers.tool),
        switch(layers.drawing),
        views::format_nudge(remembered.nudge),
        switch(remembered.auto_properties),
    );
    // The finished part is remembered once it has been switched.
    if let Some(on) = layers.finished {
        out.push_str(&format!("finished {}\n", switch(on)));
    }
    let hidden = remembered.hidden.tokens();
    if !hidden.is_empty() {
        out.push_str("hidden ");
        out.push_str(&hidden.join(" "));
        out.push('\n');
    }
    for (role, colour) in look.own.iter() {
        out.push_str(&format!("colour {} {colour}\n", role.word()));
    }
    for saved in remembered.saved_views.iter().take(MAX_SAVED) {
        let a = saved.aim;
        out.push_str(&format!(
            "view {:.4} {:.4} {:.4} {:.4} {:.4} {:.4} {}\n",
            a.around, a.above, a.back, a.pan[0], a.pan[1], a.pan[2], saved.name
        ));
    }
    for recent in &remembered.recent {
        out.push_str(&format!("recent {}\n", recent.display()));
    }
    if let Some(arrangement) = &remembered.arrangement {
        self::arrangement(&mut out, arrangement);
    }
    out
}

/// Parses one `view` line: six numbers followed by a name (which may hold
/// spaces).
fn read_view(written: &str) -> Option<Saved> {
    let mut rest = written.trim().strip_prefix("view")?.trim_start();
    let mut nums = [0.0_f32; 6];
    for slot in &mut nums {
        let end = rest.find(char::is_whitespace)?;
        *slot = rest[..end].parse().ok()?;
        rest = rest[end..].trim_start();
    }
    if rest.is_empty() {
        return None;
    }
    let aim = Aim {
        around: nums[0],
        above: nums[1],
        back: nums[2],
        pan: [nums[3], nums[4], nums[5]],
    };
    if !aim.valid() {
        return None;
    }
    Some(Saved {
        name: rest.to_string(),
        aim: aim.clamped(),
    })
}

/// The lines of an arrangement, each with its number and its words.
type Lines<'a> = std::iter::Peekable<std::vec::IntoIter<(usize, Vec<&'a str>)>>;

fn halves(lines: &mut Lines<'_>, end: usize) -> Result<Arrangement, Unread> {
    let (line, words) = lines.next().ok_or(Unread {
        line: end,
        fault: Fault::Halves,
    })?;
    let fault = |fault| Unread { line, fault };
    match words.as_slice() {
        ["split", way, share] => {
            let axis = match *way {
                "side-by-side" => Axis::Vertical,
                "stacked" => Axis::Horizontal,
                _ => return Err(fault(Fault::Axis)),
            };
            let ratio: f32 = share.parse().map_err(|_| fault(Fault::Share))?;
            let a = Box::new(halves(lines, end)?);
            let b = Box::new(halves(lines, end)?);
            Ok(Arrangement::Split { axis, ratio, a, b })
        }
        ["split", ..] => Err(fault(Fault::Length)),
        [_, kinds @ ..] => {
            let mut tabs = Tabs {
                kinds: Vec::new(),
                front: 0,
            };
            let mut fronts = 0;
            for (at, word) in kinds.iter().enumerate() {
                let token = word.strip_suffix(FRONT);
                if token.is_some() {
                    tabs.front = at;
                    fronts += 1;
                }
                let kind = Kind::of(token.unwrap_or(word)).ok_or(fault(Fault::Kind))?;
                tabs.kinds.push(kind);
            }
            if fronts > 1 {
                return Err(fault(Fault::Front));
            }
            Ok(Arrangement::Tabs(tabs))
        }
        [] => Err(fault(Fault::Length)),
    }
}

/// What a text remembers, if it is one that [`write`] wrote.
pub fn read(text: &str) -> Result<Remembered, Unread> {
    let mut remembered = Remembered::default();
    let mut arranged = Vec::new();
    let mut end = 1;
    for (at, written) in text.lines().enumerate() {
        let line = at + 1;
        end = line + 1;
        let fault = |fault| Unread { line, fault };
        let on = |word: &str| match word {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err(fault(Fault::Switch)),
        };
        let words: Vec<&str> = written.split_whitespace().collect();
        match words.as_slice() {
            [] => {}
            ["theme", ..] => {
                // A theme's name may have spaces in it.
                let name = written.trim().strip_prefix("theme").unwrap_or("").trim();
                remembered.look.theme = theme::named(name).ok_or(fault(Fault::Theme))?;
            }
            ["clouds", word] => {
                remembered.look.clouds = Clouds::named(word).ok_or(fault(Fault::Clouds))?;
            }
            ["drifting", word] => remembered.look.drifting = on(word)?,
            ["stock", word] => remembered.layers.stock = on(word)?,
            ["finished", word] => remembered.layers.finished = Some(on(word)?),
            ["path", word] => remembered.layers.path = on(word)?,
            ["tool", word] => remembered.layers.tool = on(word)?,
            ["drawing", word] => remembered.layers.drawing = on(word)?,
            ["nudge", word] => {
                remembered.nudge = views::parse_nudge(word).ok_or(fault(Fault::Nudge))?;
            }
            ["auto-properties", word] => remembered.auto_properties = on(word)?,
            ["hidden", kinds @ ..] => {
                for word in kinds {
                    let kind = Kind::of(word).ok_or(fault(Fault::Kind))?;
                    remembered.hidden.set(kind, true);
                }
            }
            ["colour", role, colour] => {
                let role = Role::named(role).ok_or(fault(Fault::Role))?;
                let colour = Hex::read(colour).ok_or(fault(Fault::Colour))?;
                remembered.look.own.set(role, Some(colour));
            }
            ["view", ..] => {
                let saved = read_view(written).ok_or(fault(Fault::View))?;
                if remembered.saved_views.len() < MAX_SAVED {
                    remembered.saved_views.push(saved);
                }
            }
            ["recent", _, ..] => {
                // A path may have spaces in it.
                let path = written.trim().strip_prefix("recent").unwrap_or("").trim();
                remembered.recent.push(PathBuf::from(path));
            }
            ["clouds" | "drifting" | "stock" | "path" | "tool" | "drawing" | "nudge"
            | "auto-properties" | "colour" | "recent", ..] => {
                return Err(fault(Fault::Length));
            }
            ["split" | "tabs", ..] => arranged.push((line, words)),
            _ => return Err(fault(Fault::Word)),
        }
    }
    if let Some((first, _)) = arranged.first() {
        let first = *first;
        let mut lines = arranged.into_iter().peekable();
        let arrangement = halves(&mut lines, end)?;
        if let Some((line, _)) = lines.peek() {
            return Err(Unread {
                line: *line,
                fault: Fault::Halves,
            });
        }
        remembered.arrangement = Some(arrangement.whole().ok_or(Unread {
            line: first,
            fault: Fault::Panes,
        })?);
    }
    Ok(remembered)
}

/// The variable of the environment that names the file to remember in, in
/// the place of the one among the user's settings.
pub const PLACE: &str = "BEDEV_WINDOW";

/// The file the window remembers in: the one the environment names, or
/// `bedev/window.txt` where this system keeps a user's settings. Nothing
/// when the environment says neither.
pub fn place() -> Option<PathBuf> {
    let said = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    if let Some(file) = said(PLACE) {
        return Some(PathBuf::from(file));
    }
    let settings = if cfg!(windows) {
        PathBuf::from(said("APPDATA")?)
    } else if cfg!(target_os = "macos") {
        PathBuf::from(said("HOME")?).join("Library/Application Support")
    } else {
        match said("XDG_CONFIG_HOME") {
            Some(settings) => PathBuf::from(settings),
            None => PathBuf::from(said("HOME")?).join(".config"),
        }
    };
    Some(settings.join("bedev").join("window.txt"))
}

/// What a file remembers. A file that is not there, or does not read,
/// remembers nothing, and the window opens as it first did.
pub fn load(file: &Path) -> Remembered {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| read(&text).ok())
        .unwrap_or_default()
}

/// How long nothing more must come before what came last is written.
const SETTLED: Duration = Duration::from_millis(400);

/// Puts a text in a file's place whole, making the folder it is in.
fn put(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let beside = file.with_extension("writing");
    std::fs::write(&beside, text)?;
    std::fs::rename(&beside, file)
}

/// What writes the file the window remembers in, off the thread that
/// draws. Of texts that come one upon another only the last is written.
pub struct Saver {
    texts: Option<Sender<String>>,
    thread: Option<JoinHandle<()>>,
}

impl Saver {
    pub fn spawn(file: PathBuf) -> Self {
        let (texts, coming) = mpsc::channel::<String>();
        let thread = std::thread::spawn(move || {
            while let Ok(mut text) = coming.recv() {
                let mut open = true;
                while open {
                    match coming.recv_timeout(SETTLED) {
                        Ok(newer) => text = newer,
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => open = false,
                    }
                }
                if let Err(why) = put(&file, &text) {
                    eprintln!("bedev ui: {}: {why}", file.display());
                }
                if !open {
                    return;
                }
            }
        });
        Self {
            texts: Some(texts),
            thread: Some(thread),
        }
    }

    /// Asks for this text to be written.
    pub fn send(&self, text: String) {
        if let Some(texts) = &self.texts {
            // A thread that has ended has nothing to write with.
            let _ = texts.send(text);
        }
    }
}

impl Drop for Saver {
    /// What was last asked for is written before the window is gone.
    fn drop(&mut self) {
        self.texts.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs(kinds: &[Kind], front: usize) -> Arrangement {
        Arrangement::Tabs(Tabs {
            kinds: kinds.to_vec(),
            front,
        })
    }

    fn arranged() -> Remembered {
        let mut look = Look {
            theme: theme::named("Tokyo Night").unwrap(),
            clouds: Clouds::Glows,
            drifting: false,
            ..Look::default()
        };
        look.own.set(Role::Fault, Hex::read("#ff8000"));
        look.own.set(Role::Behind, Hex::read("#10203040"));
        look.own.set(Role::DrawnChosen, Hex::read("#abcdef"));
        let mut hidden = Hidden::default();
        hidden.set(Kind::Text, true);
        hidden.set(Kind::Report, true);
        Remembered {
            look,
            layers: Layers {
                stock: true,
                finished: Some(false),
                path: false,
                tool: true,
                drawing: false,
            },
            nudge: 5.5,
            saved_views: vec![Saved {
                name: "Bevel closeup".to_string(),
                aim: Aim {
                    around: -0.25,
                    above: 0.5,
                    back: 0.75,
                    pan: [0.125, -0.25, 0.0],
                },
            }],
            hidden,
            auto_properties: false,
            arrangement: Some(Arrangement::Split {
                axis: Axis::Vertical,
                ratio: 0.3125,
                a: Box::new(tabs(&[Kind::Outline, Kind::Look, Kind::Properties], 1)),
                b: Box::new(Arrangement::Split {
                    axis: Axis::Horizontal,
                    ratio: 0.7,
                    a: Box::new(tabs(&[Kind::View], 0)),
                    b: Box::new(tabs(&[Kind::Text, Kind::Program, Kind::Report], 1)),
                }),
            }),
            recent: vec![
                PathBuf::from("/work/my parts/plate.part"),
                PathBuf::from("/work/bracket.part"),
            ],
        }
    }

    #[test]
    fn what_is_remembered_is_written_a_line_to_each_thing() {
        assert_eq!(
            write(&arranged()),
            "theme Tokyo Night
clouds glows
drifting off
stock on
path off
tool on
drawing off
nudge 5.5
auto-properties off
finished off
hidden text report
colour behind #10203040
colour fault #ff8000
colour drawing-chosen #abcdef
view -0.2500 0.5000 0.7500 0.1250 -0.2500 0.0000 Bevel closeup
recent /work/my parts/plate.part
recent /work/bracket.part
split side-by-side 0.3125
tabs outline look* properties
split stacked 0.7000
tabs view*
tabs text program* report
"
        );
    }

    #[test]
    fn a_project_opened_is_first_among_the_last_opened_and_there_once() {
        let mut recent = Vec::new();
        for name in ["a", "b", "c", "b"] {
            note(&mut recent, PathBuf::from(name));
        }
        assert_eq!(recent, ["b", "c", "a"].map(PathBuf::from));
        for at in 0..RECENT + 3 {
            note(&mut recent, PathBuf::from(format!("more{at}")));
        }
        assert_eq!(recent.len(), RECENT);
        assert_eq!(recent[0], PathBuf::from(format!("more{}", RECENT + 2)));
    }

    #[test]
    fn what_is_written_reads_back_as_what_was_remembered() {
        let mut all = vec![Remembered::default(), arranged()];
        for project in [true, false] {
            all.push(Remembered {
                arrangement: Some(Arrangement::first(project).whole().unwrap()),
                ..Remembered::default()
            });
        }
        for (at, _) in theme::THEMES.iter().enumerate() {
            let mut one = arranged();
            one.look.theme = at;
            all.push(one);
        }
        for remembered in all {
            let text = write(&remembered);
            let back = read(&text).unwrap_or_else(|why| panic!("{why}\n{text}"));
            assert_eq!(back, remembered);
            assert_eq!(write(&back), text);
        }
    }

    #[test]
    fn nothing_written_remembers_nothing() {
        assert_eq!(read(""), Ok(Remembered::default()));
        assert_eq!(read("\n  \n"), Ok(Remembered::default()));
        // What is not said stays as a window first has it.
        let only = read("theme Nord\n").unwrap();
        assert_eq!(only.look.theme().name, "Nord");
        assert_eq!(only.arrangement, None);
        assert_eq!(only.layers, Layers::default());
        assert!(only.saved_views.is_empty());
    }

    #[test]
    fn a_tab_with_no_mark_leaves_the_first_in_front_and_a_lacking_kind_is_added() {
        let read = read("split stacked 0.5\ntabs view text\ntabs outline\n").unwrap();
        let Some(Arrangement::Split { a, .. }) = read.arrangement else {
            panic!("the arrangement is divided");
        };
        assert_eq!(
            *a,
            tabs(
                &[
                    Kind::View,
                    Kind::Text,
                    Kind::Properties,
                    Kind::Program,
                    Kind::Look,
                    Kind::Report
                ],
                0
            )
        );
    }

    #[test]
    fn a_text_that_is_damaged_says_where_and_why() {
        let fault = |text: &str| {
            let unread = read(text).expect_err(text);
            (unread.line, unread.fault)
        };
        assert_eq!(fault("theme Nord\nglass on\n"), (2, Fault::Word));
        assert_eq!(fault("theme Nordic\n"), (1, Fault::Theme));
        assert_eq!(fault("clouds cumulus\n"), (1, Fault::Clouds));
        assert_eq!(fault("clouds\n"), (1, Fault::Length));
        assert_eq!(fault("\ndrifting maybe\n"), (2, Fault::Switch));
        assert_eq!(fault("drawing on off\n"), (1, Fault::Length));
        assert_eq!(fault("view 0 0 1 0 0 0\n"), (1, Fault::View));
        assert_eq!(fault("view nope 0 1 0 0 0 bad\n"), (1, Fault::View));
        assert_eq!(fault("view 0 0 -1 0 0 0 negback\n"), (1, Fault::View));
        assert_eq!(fault("nudge 0\n"), (1, Fault::Nudge));
        assert_eq!(fault("nudge 200\n"), (1, Fault::Nudge));
        assert_eq!(fault("colour glow #ffffff\n"), (1, Fault::Role));
        assert_eq!(fault("colour fault red\n"), (1, Fault::Colour));
        assert_eq!(fault("colour fault\n"), (1, Fault::Length));
        assert_eq!(
            fault("split across 0.5\ntabs view\ntabs text\n"),
            (1, Fault::Axis)
        );
        assert_eq!(
            fault("split stacked half\ntabs view\ntabs text\n"),
            (1, Fault::Share)
        );
        assert_eq!(
            fault("split stacked\ntabs view\ntabs text\n"),
            (1, Fault::Length)
        );
        assert_eq!(fault("tabs view door\n"), (1, Fault::Kind));
        assert_eq!(fault("tabs view* text*\n"), (1, Fault::Front));
        // A divided place with one half, and a half too many.
        assert_eq!(fault("split stacked 0.5\ntabs view\n"), (3, Fault::Halves));
        assert_eq!(fault("tabs view\ntabs text\n"), (2, Fault::Halves));
        // A place with no tab, and a kind of pane twice.
        assert_eq!(fault("theme Nord\ntabs\n"), (2, Fault::Panes));
        assert_eq!(
            fault("split stacked 0.5\ntabs view\ntabs text view\n"),
            (1, Fault::Panes)
        );
        assert!(read("theme Nordic\n")
            .unwrap_err()
            .to_string()
            .starts_with("line 1 "));
    }

    #[test]
    fn a_file_that_is_damaged_or_not_there_remembers_nothing() {
        let folder = std::env::temp_dir().join(format!("bedev-remembered-{}", std::process::id()));
        let file = folder.join("deeper").join("window.txt");
        assert_eq!(load(&file), Remembered::default());

        // Whoever saves makes the folder, and what was last asked for is
        // in the file once the saver is gone.
        let saver = Saver::spawn(file.clone());
        saver.send("theme Nord\n".to_string());
        saver.send(write(&arranged()));
        drop(saver);
        assert_eq!(load(&file), arranged());

        std::fs::write(&file, "theme Tokyo Night\nsplit stacked 0.5\ntabs view\n").unwrap();
        assert_eq!(load(&file), Remembered::default());
        std::fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(load(&file), Remembered::default());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
