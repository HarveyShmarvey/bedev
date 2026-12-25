//! What the window remembers from one run to the next of how it is looked
//! at: its look, how its panes are arranged, and how large it stands and
//! where. It is kept as a small text among the user's own settings, never
//! in the project.
//!
//! The text is read a line at a time. A line that is damaged is left out
//! and says so, and every other line is read. A line that begins with a
//! word this build does not know is another build's: it is kept, and
//! written again as it was.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use iced::widget::pane_grid::Axis;

use crate::clouds::Clouds;
use crate::look::{Aa, Backdrop, Look, Scale};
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
    /// True when the timeline along the window's bottom is closed. It is
    /// written among the hidden panes, by its own word.
    pub timeline_closed: bool,
    /// True when the strip along the window's bottom does not say how the
    /// frames come. It is written among the hidden panes, by its own
    /// word.
    pub frames_hidden: bool,
    /// When true, Properties auto-collapses on empty-viewport click / Esc and
    /// re-opens when a statement is chosen.
    pub auto_properties: bool,
    /// How the panes of a window on a project are arranged. Nothing until
    /// one has been.
    pub arrangement: Option<Arrangement>,
    /// The projects last opened, the latest first, each by its whole
    /// path.
    pub recent: Vec<PathBuf>,
    /// When each of those was last opened, as far as it is known: in
    /// seconds since the first of 1970.
    pub last_opened: Vec<(PathBuf, u64)>,
    /// How large the window stands, and where.
    pub bounds: Bounds,
    /// The lines of the text that begin with a word not known here, as
    /// they were written.
    pub unknown: Vec<String>,
    /// The version the text says it is of: this build's, or a later one's
    /// that wrote lines this one keeps.
    pub version: u32,
}

/// The version of the text this build writes. A text that says none was
/// written before there were versions.
pub const VERSION: u32 = 1;

/// How large a window stands and where, as far as it is known.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bounds {
    /// How wide and how high it is inside, in the units its widgets are
    /// laid out in, while it is not maximized.
    pub size: Option<[u32; 2]>,
    /// Where its top left corner is on the screens, in pixels, while it
    /// is not maximized.
    pub place: Option<[i32; 2]>,
    pub maximized: bool,
}

impl Bounds {
    /// Where the window's top left corner is to be put, if enough of a
    /// window put there would be on one of `screens`, each given by its
    /// top left corner and its size in pixels, for it to be seen and
    /// taken hold of. `size` is the window's in pixels.
    pub fn seen(&self, size: [u32; 2], screens: &[([i32; 2], [u32; 2])]) -> Option<[i32; 2]> {
        let place = self.place?;
        // The share of one side that lies on a screen's.
        let shared = |at: i32, long: u32, from: i32, across: u32| {
            let (at, from) = (i64::from(at), i64::from(from));
            let ends = (at + i64::from(long)).min(from + i64::from(across));
            ends - at.max(from)
        };
        let on = |(corner, screen): &([i32; 2], [u32; 2])| {
            shared(place[0], size[0], corner[0], screen[0]) >= SEEN[0]
                && shared(place[1], size[1], corner[1], screen[1]) >= SEEN[1]
                // Its top, which it is moved by, is not above the screen.
                && i64::from(place[1]) >= i64::from(corner[1]) - SEEN[1]
        };
        screens.iter().any(on).then_some(place)
    }
}

/// How much of a window, across and down, must be on a screen for the
/// window to be put where it was.
const SEEN: [i64; 2] = [120, 60];

/// The least and the most a window is remembered to be across or high.
const SIZES: std::ops::RangeInclusive<u32> = 100..=32_000;

impl Default for Remembered {
    fn default() -> Self {
        Self {
            look: Look::default(),
            layers: Layers::default(),
            nudge: DEFAULT_NUDGE,
            saved_views: Vec::new(),
            hidden: Hidden::default(),
            timeline_closed: false,
            frames_hidden: false,
            auto_properties: true,
            arrangement: None,
            recent: Vec::new(),
            last_opened: Vec::new(),
            bounds: Bounds::default(),
            unknown: Vec::new(),
            version: VERSION,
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

/// Puts a project that was opened at `at`, in seconds since the first of
/// 1970, first among the ones last opened, and keeps when: of those
/// still among them alone.
pub fn noted(
    recent: &mut Vec<PathBuf>,
    last_opened: &mut Vec<(PathBuf, u64)>,
    opened: PathBuf,
    at: u64,
) {
    last_opened.retain(|(other, _)| *other != opened);
    last_opened.push((opened.clone(), at));
    note(recent, opened);
    last_opened.retain(|(other, _)| recent.contains(other));
}

/// Now, in seconds since the first of 1970.
pub fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

/// How long ago `then` was at `now`, both in seconds since the first of
/// 1970, in words.
pub fn ago(now: u64, then: u64) -> String {
    let (minutes, hours, days) = {
        let seconds = now.saturating_sub(then);
        (seconds / 60, seconds / 3600, seconds / 86_400)
    };
    match (minutes, hours, days) {
        (0, ..) => "just now".to_string(),
        (minutes, 0, _) => format!("{minutes} min ago"),
        (_, hours, 0) => format!("{hours} h ago"),
        (_, _, 1) => "1 day ago".to_string(),
        (_, _, days) => format!("{days} days ago"),
    }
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
    /// The version is no whole number.
    Version,
    /// A size is not two whole numbers a window can be across and high.
    Size,
    /// A place is not two whole numbers.
    Place,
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
    /// There is no such surface backdrop.
    Backdrop,
    /// There is no such antialiasing setting.
    Aa,
    /// There is no such UI scale preset.
    Scale,
    /// When a project was opened is no whole number of seconds.
    Opened,
}

impl std::fmt::Display for Unread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self.fault {
            Fault::Version => "gives a version that is no whole number",
            Fault::Size => "gives a size that is not a width and a height a window can have",
            Fault::Place => "gives a place that is not two whole numbers",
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
            Fault::Backdrop => "names a surface there is not",
            Fault::Aa => "names an antialiasing mode there is not",
            Fault::Scale => "names a UI scale there is not",
            Fault::Opened => "says a project was opened at what is no whole number of seconds",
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

/// The text that remembers this: its version, a line for each thing, the
/// lines kept that this build does not know, and then the arrangement,
/// each divided place before its two halves.
pub fn write(remembered: &Remembered) -> String {
    let look = &remembered.look;
    let layers = remembered.layers;
    let mut out = format!("version {}\n", remembered.version.max(VERSION));
    let bounds = remembered.bounds;
    if let Some([wide, high]) = bounds.size {
        out.push_str(&format!("size {wide} {high}\n"));
    }
    if let Some([x, y]) = bounds.place {
        out.push_str(&format!("place {x} {y}\n"));
    }
    if bounds.maximized {
        out.push_str("maximized on\n");
    }
    out += &format!(
        "theme {}\nsurface {}\nclouds {}\ndrifting {}\naa {}\nscale {}\nmenu-bar {}\nstock {}\npath {}\ntool {}\ndrawing {}\nnudge {}\nauto-properties {}\n",
        look.theme().name,
        look.backdrop.word(),
        look.clouds.word(),
        switch(look.drifting),
        look.aa.word(),
        look.scale.word(),
        switch(look.menu_bar),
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
    if layers.grid {
        out.push_str("grid on\n");
    }
    let mut hidden = remembered.hidden.tokens();
    if remembered.timeline_closed {
        hidden.push(crate::timeline::WORD);
    }
    if remembered.frames_hidden {
        hidden.push(FRAMES);
    }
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
    for (path, at) in &remembered.last_opened {
        if remembered.recent.contains(path) {
            out.push_str(&format!("opened {at} {}\n", path.display()));
        }
    }
    for line in &remembered.unknown {
        out.push_str(line);
        out.push('\n');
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

/// Takes in what one line says that is no line of the arrangement. False
/// when it begins with a word not known here, and the fault when what
/// follows a word that is known is not what the word asks for: then
/// nothing of the line is taken in.
fn line(remembered: &mut Remembered, written: &str, words: &[&str]) -> Result<bool, Fault> {
    let on = |word: &str| match word {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(Fault::Switch),
    };
    match words {
        [] => {}
        ["version", word] => {
            let version: u32 = word.parse().map_err(|_| Fault::Version)?;
            remembered.version = version.max(VERSION);
        }
        ["size", wide, high] => {
            let side = |word: &str| word.parse().ok().filter(|side| SIZES.contains(side));
            let size = side(wide).zip(side(high)).ok_or(Fault::Size)?;
            remembered.bounds.size = Some([size.0, size.1]);
        }
        ["place", x, y] => {
            let place = x.parse().ok().zip(y.parse().ok()).ok_or(Fault::Place)?;
            remembered.bounds.place = Some([place.0, place.1]);
        }
        ["maximized", word] => remembered.bounds.maximized = on(word)?,
        ["theme", ..] => {
            // A theme's name may have spaces in it.
            let name = written.trim().strip_prefix("theme").unwrap_or("").trim();
            remembered.look.theme = theme::named(name).ok_or(Fault::Theme)?;
        }
        ["surface", word] => {
            remembered.look.backdrop = Backdrop::named(word).ok_or(Fault::Backdrop)?;
        }
        ["clouds", word] => {
            remembered.look.clouds = Clouds::named(word).ok_or(Fault::Clouds)?;
        }
        ["drifting", word] => remembered.look.drifting = on(word)?,
        ["aa", word] => {
            remembered.look.aa = Aa::named(word).ok_or(Fault::Aa)?;
        }
        ["scale", word] => {
            remembered.look.scale = Scale::named(word).ok_or(Fault::Scale)?;
        }
        ["menu-bar", word] => remembered.look.menu_bar = on(word)?,
        ["stock", word] => remembered.layers.stock = on(word)?,
        ["finished", word] => remembered.layers.finished = Some(on(word)?),
        ["path", word] => remembered.layers.path = on(word)?,
        ["tool", word] => remembered.layers.tool = on(word)?,
        ["drawing", word] => remembered.layers.drawing = on(word)?,
        ["grid", word] => remembered.layers.grid = on(word)?,
        ["nudge", word] => {
            remembered.nudge = views::parse_nudge(word).ok_or(Fault::Nudge)?;
        }
        ["auto-properties", word] => remembered.auto_properties = on(word)?,
        ["hidden", kinds @ ..] => {
            // The timeline is hidden as a pane is, and is none of the
            // grid's; and so is how the frames come.
            let timeline = |word: &&&str| **word == crate::timeline::WORD;
            let frames = |word: &&&str| **word == FRAMES;
            let panes = kinds.iter().filter(|word| !timeline(word) && !frames(word));
            let panes: Option<Vec<Kind>> = panes.map(|word| Kind::of(word)).collect();
            for kind in panes.ok_or(Fault::Kind)? {
                remembered.hidden.set(kind, true);
            }
            remembered.timeline_closed |= kinds.iter().any(|word| timeline(&word));
            remembered.frames_hidden |= kinds.iter().any(|word| frames(&word));
        }
        ["colour", role, colour] => {
            let role = Role::named(role).ok_or(Fault::Role)?;
            let colour = Hex::read(colour).ok_or(Fault::Colour)?;
            remembered.look.own.set(role, Some(colour));
        }
        ["view", ..] => {
            let saved = read_view(written).ok_or(Fault::View)?;
            if remembered.saved_views.len() < MAX_SAVED {
                remembered.saved_views.push(saved);
            }
        }
        ["recent", _, ..] => {
            // A path may have spaces in it.
            let path = written.trim().strip_prefix("recent").unwrap_or("").trim();
            remembered.recent.push(PathBuf::from(path));
        }
        ["opened", at, _, ..] => {
            let at: u64 = at.parse().map_err(|_| Fault::Opened)?;
            // A path may have spaces in it.
            let rest = written.trim().strip_prefix("opened").unwrap_or("").trim();
            let path = rest
                .split_once(char::is_whitespace)
                .map_or("", |(_, path)| path);
            let path = PathBuf::from(path.trim());
            remembered.last_opened.retain(|(other, _)| *other != path);
            remembered.last_opened.push((path, at));
        }
        ["version" | "size" | "place" | "maximized" | "surface" | "clouds" | "drifting" | "aa"
        | "scale" | "menu-bar" | "stock" | "finished" | "path" | "tool" | "drawing" | "grid"
        | "nudge" | "auto-properties" | "colour" | "recent" | "opened", ..] => {
            return Err(Fault::Length);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// The arrangement its lines say, which are all of them and no more.
fn arranged(arranged: Vec<(usize, Vec<&str>)>, end: usize) -> Result<Arrangement, Unread> {
    let first = arranged.first().map_or(end, |(line, _)| *line);
    let mut lines = arranged.into_iter().peekable();
    let arrangement = halves(&mut lines, end)?;
    if let Some((line, _)) = lines.peek() {
        return Err(Unread {
            line: *line,
            fault: Fault::Halves,
        });
    }
    arrangement.whole().ok_or(Unread {
        line: first,
        fault: Fault::Panes,
    })
}

/// What a text remembers, and what is wrong with the lines of it that are
/// damaged, which are left out: each of them alone, but for the lines of
/// the arrangement, which are left out together. The lines that begin
/// with a word not known here are kept as they are.
pub fn read(text: &str) -> (Remembered, Vec<Unread>) {
    let mut remembered = Remembered::default();
    let mut faults = Vec::new();
    let mut arrangement = Vec::new();
    let mut end = 1;
    for (at, written) in text.lines().enumerate() {
        let number = at + 1;
        end = number + 1;
        let words: Vec<&str> = written.split_whitespace().collect();
        if matches!(words.first(), Some(&"split" | &"tabs")) {
            arrangement.push((number, words));
            continue;
        }
        match line(&mut remembered, written, &words) {
            Ok(true) => {}
            Ok(false) => remembered.unknown.push(written.trim().to_string()),
            Err(fault) => faults.push(Unread {
                line: number,
                fault,
            }),
        }
    }
    if !arrangement.is_empty() {
        match arranged(arrangement, end) {
            Ok(arrangement) => remembered.arrangement = Some(arrangement),
            Err(unread) => faults.push(unread),
        }
    }
    // When a project was opened is kept only while it is among the last
    // opened.
    let recent = &remembered.recent;
    remembered
        .last_opened
        .retain(|(path, _)| recent.contains(path));
    (remembered, faults)
}

/// The variable of the environment that names the file to remember in, in
/// the place of the one among the user's settings.
pub const PLACE: &str = "BEDEV_WINDOW";

/// The word how the frames come goes by: what shows and hides it, and
/// what it is written as among the hidden panes.
pub const FRAMES: &str = "frames";

/// The file the window remembers in: the one the environment names, or
/// `window.txt` in the user's settings (`bedev_project::settings_place`),
/// wherever the library is. Nothing when the environment says neither.
pub fn place() -> Option<PathBuf> {
    match std::env::var_os(PLACE).filter(|value| !value.is_empty()) {
        Some(file) => Some(PathBuf::from(file)),
        None => Some(bedev_project::settings_place()?.join("window.txt")),
    }
}

/// What a file remembers. A file that is not there, or is no text,
/// remembers nothing, and the window opens as it first did. Each line of
/// it that is damaged is said, and left out.
pub fn load(file: &Path) -> Remembered {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Remembered::default();
    };
    let (remembered, faults) = read(&text);
    for fault in faults {
        eprintln!("bedev ui: {}: {fault}", file.display());
    }
    remembered
}

/// What a window opens remembering, and what writes what it remembers
/// from then on, in the file at `place`. A window opened `fresh` opens as
/// a window first does, and neither reads the file nor writes it.
pub fn open(place: Option<PathBuf>, fresh: bool) -> (Remembered, Option<Saver>) {
    match place.filter(|_| !fresh) {
        Some(file) => (load(&file), Some(Saver::spawn(file))),
        None => (Remembered::default(), None),
    }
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
            timeline_closed: true,
            frames_hidden: true,
            look,
            layers: Layers {
                stock: true,
                finished: Some(false),
                path: false,
                tool: true,
                drawing: false,
                fixtures: true,
                grid: false,
                seen: crate::views::Seen::Plain,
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
                    b: Box::new(tabs(
                        &[Kind::Text, Kind::Program, Kind::Sheet, Kind::Report],
                        1,
                    )),
                }),
            }),
            recent: vec![
                PathBuf::from("/work/my parts/plate.part"),
                PathBuf::from("/work/bracket.part"),
            ],
            last_opened: vec![(PathBuf::from("/work/my parts/plate.part"), 1_798_000_000)],
            bounds: Bounds {
                size: Some([1400, 900]),
                place: Some([-1200, 40]),
                maximized: true,
            },
            unknown: vec!["timeline on".to_string()],
            version: VERSION,
        }
    }

    /// What a text remembers, which must have no fault.
    fn sound(text: &str) -> Remembered {
        let (remembered, faults) = read(text);
        assert_eq!(faults, [], "{text}");
        remembered
    }

    #[test]
    fn what_is_remembered_is_written_a_line_to_each_thing() {
        assert_eq!(
            write(&arranged()),
            "version 1
size 1400 900
place -1200 40
maximized on
theme Tokyo Night
surface solid
clouds glows
drifting off
aa 4x
scale 100%
menu-bar off
stock on
path off
tool on
drawing off
nudge 5.5
auto-properties off
finished off
hidden text report timeline frames
colour behind #10203040
colour fault #ff8000
colour drawing-chosen #abcdef
view -0.2500 0.5000 0.7500 0.1250 -0.2500 0.0000 Bevel closeup
recent /work/my parts/plate.part
recent /work/bracket.part
opened 1798000000 /work/my parts/plate.part
timeline on
split side-by-side 0.3125
tabs outline look* properties
split stacked 0.7000
tabs view*
tabs text program* sheet report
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
    fn when_a_project_was_opened_is_kept_while_it_is_among_the_last_opened() {
        let (mut recent, mut when) = (Vec::new(), Vec::new());
        for (at, name) in ["a", "b", "a"].into_iter().enumerate() {
            noted(&mut recent, &mut when, PathBuf::from(name), 100 + at as u64);
        }
        assert_eq!(recent, ["a", "b"].map(PathBuf::from));
        let mut sorted = when.clone();
        sorted.sort();
        assert_eq!(
            sorted,
            [(PathBuf::from("a"), 102), (PathBuf::from("b"), 101)]
        );
        // One no longer among the last opened is forgotten with its time.
        for at in 0..RECENT {
            noted(
                &mut recent,
                &mut when,
                PathBuf::from(format!("more{at}")),
                7,
            );
        }
        assert_eq!(when.len(), RECENT);
        assert!(when
            .iter()
            .all(|(path, at)| recent.contains(path) && *at == 7));

        // The time is written a line to each, and neither a time that is
        // no number nor one of a project not among the last opened is
        // taken in.
        let text = "recent /a b/c.part\nopened 12 /a b/c.part\nopened 5 /gone.part\n";
        let read = sound(text);
        assert_eq!(read.last_opened, [(PathBuf::from("/a b/c.part"), 12)]);
        assert_eq!(write(&read).matches("opened ").count(), 1);
        let (read, faults) = super::read("recent /c.part\nopened soon /c.part\nopened 3\n");
        assert!(read.last_opened.is_empty() && read.unknown.is_empty());
        let faults: Vec<_> = faults.iter().map(|unread| unread.fault).collect();
        assert_eq!(faults, [Fault::Opened, Fault::Length]);
    }

    #[test]
    fn how_long_ago_is_said_in_minutes_hours_and_days() {
        let said = |seconds: u64| ago(1_000_000, 1_000_000 - seconds);
        assert_eq!(said(0), "just now");
        assert_eq!(said(59), "just now");
        assert_eq!(said(60), "1 min ago");
        assert_eq!(said(3599), "59 min ago");
        assert_eq!(said(3600), "1 h ago");
        assert_eq!(said(86_399), "23 h ago");
        assert_eq!(said(86_400), "1 day ago");
        assert_eq!(said(9 * 86_400 + 5), "9 days ago");
        // A clock set back says nothing odd.
        assert_eq!(ago(5, 10), "just now");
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
            let back = sound(&text);
            assert_eq!(back, remembered);
            assert_eq!(write(&back), text);
        }
    }

    #[test]
    fn nothing_written_remembers_nothing() {
        assert_eq!(sound(""), Remembered::default());
        assert_eq!(sound("\n  \n"), Remembered::default());
        // What is not said stays as a window first has it.
        let only = sound("theme Nord\n");
        assert_eq!(only.look.theme().name, "Nord");
        assert_eq!(only.arrangement, None);
        assert_eq!(only.layers, Layers::default());
        assert!(only.saved_views.is_empty());
    }

    #[test]
    fn a_tab_with_no_mark_leaves_the_first_in_front_and_a_lacking_kind_is_added() {
        let read = sound("split stacked 0.5\ntabs view text\ntabs outline\n");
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
                    Kind::Report,
                    Kind::Sheet
                ],
                0
            )
        );
    }

    #[test]
    fn a_text_that_is_damaged_says_where_and_why() {
        let fault = |text: &str| {
            let (_, faults) = read(text);
            assert_eq!(faults.len(), 1, "{text}: {faults:?}");
            (faults[0].line, faults[0].fault)
        };
        assert_eq!(fault("version one\n"), (1, Fault::Version));
        assert_eq!(fault("version 1 2\n"), (1, Fault::Length));
        assert_eq!(fault("size 1400\n"), (1, Fault::Length));
        assert_eq!(fault("size wide 900\n"), (1, Fault::Size));
        assert_eq!(fault("size 0 900\n"), (1, Fault::Size));
        assert_eq!(fault("place 10 down\n"), (1, Fault::Place));
        assert_eq!(fault("maximized yes\n"), (1, Fault::Switch));
        assert_eq!(fault("hidden text door\n"), (1, Fault::Kind));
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
        assert!(read("theme Nordic\n").1[0]
            .to_string()
            .starts_with("line 1 "));
    }

    #[test]
    fn how_the_frames_come_is_remembered_hidden_among_the_hidden_panes() {
        let (hidden, faults) = read("hidden frames timeline text\n");
        assert!(faults.is_empty() && hidden.frames_hidden && hidden.timeline_closed);
        assert!(hidden.hidden.is(Kind::Text));
        let (again, faults) = read(&write(&hidden));
        assert!(faults.is_empty() && again.frames_hidden);
        // Shown, as it first is, it is not written.
        assert!(!Remembered::default().frames_hidden);
        assert!(!write(&Remembered::default()).contains(FRAMES));
        assert!(!read("hidden text\n").0.frames_hidden);
    }

    #[test]
    fn the_timeline_is_remembered_closed_among_the_hidden_panes() {
        let (alone, faults) = read("hidden timeline\n");
        assert!(faults.is_empty() && alone.timeline_closed);
        assert!(alone.hidden.is_empty());
        assert_eq!(write(&alone).matches("hidden timeline\n").count(), 1);
        // Open, it is not written, and a text that does not name it has
        // it open.
        let (open, _) = read("hidden text\n");
        assert!(!open.timeline_closed && open.hidden.is(Kind::Text));
        assert!(!write(&open).contains("timeline"));
        assert!(!write(&Remembered::default()).contains("hidden"));
    }

    #[test]
    fn a_line_that_is_damaged_is_left_out_and_every_other_line_is_read() {
        let text = write(&arranged())
            .replace("theme Tokyo Night", "theme Tokyo Nite")
            .replace("nudge 5.5", "nudge 500")
            .replace("hidden text report", "hidden text door");
        let (read, faults) = read(&text);
        let lines: Vec<usize> = faults.iter().map(|fault| fault.line).collect();
        assert_eq!(lines, [5, 16, 19]);
        let whole = arranged();
        let expected = Remembered {
            look: Look {
                theme: Look::default().theme,
                ..whole.look.clone()
            },
            nudge: DEFAULT_NUDGE,
            hidden: Hidden::default(),
            timeline_closed: false,
            frames_hidden: false,
            ..whole
        };
        assert_eq!(read, expected);

        // An arrangement that is damaged is left out whole, and nothing
        // else is.
        let text = write(&arranged()).replace("tabs view*", "tabs view* door");
        let (read, faults) = super::read(&text);
        assert_eq!(faults.len(), 1);
        assert_eq!(faults[0].fault, Fault::Kind);
        assert_eq!(
            read,
            Remembered {
                arrangement: None,
                ..arranged()
            }
        );
    }

    #[test]
    fn a_line_of_a_word_not_known_is_kept_and_written_again() {
        let text = "version 7\ntheme Nord\nglass on\ntimeline 3 wide  \nnudge 30\n";
        let read = sound(text);
        assert_eq!(read.look.theme().name, "Nord");
        assert_eq!(read.nudge, 30.0);
        assert_eq!(read.unknown, ["glass on", "timeline 3 wide"]);
        // The version of whatever wrote lines this does not know stays.
        assert_eq!(read.version, 7);
        let written = write(&read);
        assert!(written.starts_with("version 7\n"), "{written}");
        assert!(
            written.contains("\nglass on\ntimeline 3 wide\n"),
            "{written}"
        );
        assert_eq!(sound(&written), read);
        // A text written before there were versions is read as it was.
        assert_eq!(sound("theme Nord\n").version, VERSION);
        assert_eq!(sound("version 0\n").version, VERSION);
    }

    #[test]
    fn a_window_is_put_where_it_was_only_where_it_would_be_seen() {
        let screens = [([0, 0], [1920, 1080]), ([-1280, 0], [1280, 1024])];
        let at = |x: i32, y: i32| {
            let bounds = Bounds {
                place: Some([x, y]),
                ..Bounds::default()
            };
            bounds.seen([1100, 720], &screens).is_some()
        };
        assert!(at(20, 20));
        assert!(at(-8, -8));
        assert!(at(-1200, 300));
        assert!(at(1700, 900));
        // Off every screen, or with only a sliver or no top on one.
        assert!(!at(3000, 20));
        assert!(!at(1900, 20));
        assert!(!at(20, 1060));
        assert!(!at(20, -400));
        assert!(!at(-5000, -5000));
        assert_eq!(Bounds::default().seen([1100, 720], &screens), None);
    }

    #[test]
    fn a_window_opened_fresh_neither_reads_nor_writes_what_is_remembered() {
        let folder = std::env::temp_dir().join(format!("bedev-fresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("window.txt");
        std::fs::write(&file, "theme Nord\n").unwrap();

        let (remembered, saver) = open(Some(file.clone()), true);
        assert_eq!(remembered, Remembered::default());
        assert!(saver.is_none());
        drop(saver);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "theme Nord\n");

        let (remembered, saver) = open(Some(file.clone()), false);
        assert_eq!(remembered.look.theme().name, "Nord");
        let saver = saver.expect("what saves");
        saver.send("theme Dracula\n".to_string());
        drop(saver);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "theme Dracula\n");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_file_that_is_no_text_or_not_there_remembers_nothing() {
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

        // A damaged line is left out, and the rest is remembered.
        std::fs::write(&file, "theme Tokyo Night\nsplit stacked 0.5\ntabs view\n").unwrap();
        assert_eq!(load(&file).look.theme().name, "Tokyo Night");
        assert_eq!(load(&file).arrangement, None);
        std::fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(load(&file), Remembered::default());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn graphics_and_menu_settings_round_trip_and_reject_bad_words() {
        let mut rem = Remembered::default();
        rem.look.backdrop = Backdrop::Glass;
        rem.look.aa = Aa::Off;
        rem.look.scale = Scale::Larger;
        rem.look.menu_bar = true;
        let written = write(&rem);
        let (read_back, faults) = read(&written);
        assert!(faults.is_empty(), "{faults:?}");
        assert_eq!(read_back.look, rem.look);

        let (_, faults) = read("surface fog\naa 8x\nscale 200%\nmenu-bar maybe\n");
        let kinds: Vec<Fault> = faults.into_iter().map(|u| u.fault).collect();
        assert_eq!(
            kinds,
            vec![Fault::Backdrop, Fault::Aa, Fault::Scale, Fault::Switch]
        );
    }
}
