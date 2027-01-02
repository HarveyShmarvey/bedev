//! The window's wording: the words and sentences the window itself says,
//! in one place, a module to each file that says them. A word that is
//! pressed is a constant, and a sentence made round what it is said of is
//! a function that takes that.
//!
//! What is not the window's own wording is not here: what a project's
//! files say and what `bedev-project` says of them, which the window
//! shows as they are; what a typed error says of itself, which stands
//! with the error; the lines printed on the terminal; and the words that
//! are also written in the text the window is remembered by (`look.rs`,
//! `theme.rs`, `palette.rs`, `clouds.rs`), which stand with what writes
//! them.

/// The shop's word for a word of a project's file, where the window shows
/// one in the file's place. The file keeps its own word: what is typed
/// into a project's text, and the text itself, are not put through
/// these.
pub(crate) mod shop {
    /// What a field of a statement is called beside its value.
    pub(crate) fn field(name: &str) -> &str {
        match name {
            "lift" => "clearance",
            "chord" => "tolerance",
            "back" => "peck retract",
            "sits" => "position on table",
            name => name,
        }
    }

    /// What a statement's kind is called where it is shown and not typed.
    pub(crate) fn kind(kind: &str) -> &str {
        match kind {
            "Extrude" => "Walls",
            kind => kind,
        }
    }
}

/// The wording of `actions.rs`.
pub(crate) mod actions {
    pub(crate) const HOLE: &str = "hole";
    pub(crate) const HOLES: &str = "holes";
    pub(crate) const SURFACE: &str = "surface";
    pub(crate) const SURFACES: &str = "surfaces";
    pub(crate) const SURFACE_OR_HOLE: &str = "surface or hole";
    pub(crate) const SURFACES_AND_HOLES: &str = "surfaces and holes";
    pub(crate) const NORMAL: &str = "normal";
}

/// The wording of `adding.rs`.
pub(crate) mod adding {
    use std::fmt::Display;

    /// What stands where a circle's `thread` is typed until something is,
    /// as the project's reader says it is written.
    pub(crate) const THREAD: &str = "dia pitch";
    /// What stands where three numbers are typed until something is.
    pub(crate) const TRIPLE: &str = "x y z";
    /// What stands where text between quotes is typed until something is.
    pub(crate) const QUOTED: &str = "\"\u{2026}\"";
    /// What is pressed to have the person pick a machine's file, which is
    /// copied beside the project.
    pub(crate) const CHOOSE: &str = "choose a machine file\u{2026}";
    /// What a statement's name goes by.
    pub(crate) const NAME: &str = "name";
    /// What is said when the library's tools are to be put in and none is
    /// chosen.
    pub(crate) const NONE_CHOSEN: &str = "no tool of the library is selected";
    pub(crate) const FROM_LIBRARY: &str = "from library\u{2026}";
    /// What the library's machines and tools stand beside.
    pub(crate) const LIBRARY: &str = "library";
    /// What the presets for a run stand beside.
    pub(crate) const PRESETS: &str = "presets";
    /// What is said where the library keeps no tools.
    pub(crate) const NO_TOOLS: &str = "the library keeps no tools";
    /// What stands where a field is named until something is typed.
    pub(crate) const MAY: &str = "a field it may have";
    /// What stands beside a field that is needed because of what another
    /// field says.
    pub(crate) const NEEDED: &str = "needed";
    pub(crate) fn there_is_no_here(name: &dyn Display) -> String {
        format!("there is no `{name}` here")
    }
    pub(crate) fn is_not_given(name: &dyn Display) -> String {
        format!("`{name}` is not given")
    }
    pub(crate) fn under(line: &dyn Display, label: &dyn Display) -> String {
        format!("under {line} {label}")
    }
    pub(crate) fn with_tool(named: &dyn Display) -> String {
        format!(" with {named}")
    }
    pub(crate) fn the_library_keeps_none_for_a(
        run: &dyn Display,
        unwrap_or_default: &dyn Display,
    ) -> String {
        format!("the library keeps none for a {run} run{unwrap_or_default}")
    }
    pub(crate) fn no_is_declared(line: &dyn Display, kind: &dyn Display) -> String {
        format!("no {line}{kind} is declared")
    }
    pub(crate) fn more_used(shown: &dyn Display) -> String {
        format!("{shown} more")
    }
    pub(crate) const ADD: &str = "add";
    pub(crate) const CANCEL: &str = "cancel";
    pub(crate) const A_STATEMENT: &str = "a statement";
    pub(crate) const USED: &str = "used";
}

/// The wording of `camera.rs`.
pub(crate) mod camera {
    use std::fmt::Display;

    pub(crate) fn click_a_surface_to_retarget(kinds: &dyn Display, field: &dyn Display) -> String {
        format!("click a {kinds} surface to retarget `{field}`")
    }
    pub(crate) const CANCEL: &str = "cancel";
}

/// The wording of `edit.rs`.
pub(crate) mod edit {
    /// What is said of a field typed with no `=` in it.
    pub(crate) const NO_EQUALS: &str = "a field is written as its name, = and its value";
    pub(crate) const NOTHING_TO_UNDO: &str = "nothing to undo";
    pub(crate) const NOTHING_TO_REDO: &str = "nothing to redo";
}

/// The wording of `facing.rs`.
pub(crate) mod facing {
    use std::fmt::Display;

    /// What begins a setup from a face, at the foot of the outline's setups.
    pub(crate) const FROM_FACE: &str = "from a face\u{2026}";
    /// What is said while a face is asked for and none is chosen.
    pub(crate) const PRESS: &str = "press the face that should face up";
    /// What puts in a setup that holds the chosen face up.
    pub(crate) const ADD: &str = "add setup";
    /// What offers a setup that faces what no setup reaches.
    pub(crate) const FACING_THIS: &str = "add a setup facing this";
    pub(crate) fn faces_up(name: &dyn Display) -> String {
        format!("`{name}` faces up")
    }
    pub(crate) const CANCEL: &str = "cancel";
}

/// The wording of `facts.rs`.
pub(crate) mod facts {
    use std::fmt::Display;

    /// What is said of a surface or a hole no setup reaches.
    pub(crate) const NO_SETUP: &str = "no setup reaches it";
    /// What is said under a run's setup when no setup reaches what the run
    /// is pointed at.
    pub(crate) const NO_SETUP_FOR_RUN: &str = "no setup reaches what the run is pointed at";
    /// What a run's row says when its setup does not reach what it is pointed
    /// at.
    pub(crate) const UNREACHED: &str = "not reached";
    pub(crate) fn at_mm(low: &dyn Display) -> String {
        format!("at {low} mm")
    }
    pub(crate) fn to_mm(low: &dyn Display, high: &dyn Display) -> String {
        format!("{low} to {high} mm")
    }
    pub(crate) fn below_the_blanks_top(at: &dyn Display, below: &dyn Display) -> String {
        format!("{at}, {below} below the blank's top")
    }
    pub(crate) fn smallest_inside_radius_a_tool_of(r: &dyn Display, r_2: &dyn Display) -> String {
        format!("smallest inside radius {r}: a tool of dia {r_2} or less fits")
    }
    pub(crate) fn chamfer(width: &dyn Display) -> String {
        format!("chamfer {width}")
    }
    pub(crate) fn rounded(radius: &dyn Display) -> String {
        format!("round {radius}")
    }
    pub(crate) fn foot_round(foot: &dyn Display) -> String {
        format!("foot round {foot}")
    }
    pub(crate) fn dia_mm(dia: &dyn Display) -> String {
        format!("{dia} mm")
    }
    pub(crate) fn to_a_point_of(angle: &dyn Display) -> String {
        format!("to a point of {angle}\u{b0}")
    }
    pub(crate) fn depth_and_bottom(depth: &dyn Display, bottom: &dyn Display) -> String {
        format!("{depth} mm, {bottom}")
    }
    pub(crate) fn like_it(holes: &dyn Display) -> String {
        format!("{holes} like it")
    }
    pub(crate) fn thread_mm(dia: &dyn Display, pitch: &dyn Display) -> String {
        format!("{dia} {pitch} mm")
    }
    pub(crate) fn dias_mm(join: &dyn Display) -> String {
        format!("{join} mm")
    }
    pub(crate) const NOT_KNOWN_WITHOUT_THE_PROJECTS_MACHINE: &str =
        "not known without the project's machine";
    pub(crate) const SHARP_INSIDE_CORNER: &str = "sharp inside corner";
    pub(crate) const SHARP_INSIDE_CORNERS: &str = "sharp inside corners";
    pub(crate) const NO_INSIDE_CORNERS: &str = "no inside corners";
    pub(crate) const TOOL_INSIDE: &str = "tool inside";
    pub(crate) const TOOL_OUTSIDE: &str = "tool outside";
    pub(crate) const THROUGH: &str = "through";
    pub(crate) const FLAT_BOTTOM: &str = "flat bottom";
    pub(crate) const NO_WALLS: &str = "no walls";
    pub(crate) const NO_OTHER_HOLE: &str = "no other hole";
    pub(crate) const NO_SETUP_REACHES_THEM_ALL: &str = "no setup reaches them all";
    pub(crate) const SETUPS: &str = "setups";
    pub(crate) const HEIGHT: &str = "height";
    pub(crate) const CORNERS: &str = "corners";
    pub(crate) const TOLERANCE: &str = "tolerance";
    pub(crate) const WALLS: &str = "walls";
    pub(crate) const ISLANDS: &str = "islands";
    pub(crate) const DIA: &str = "dia";
    pub(crate) const THREAD: &str = "thread";
    pub(crate) const DEPTH: &str = "depth";
    pub(crate) const ALIKE: &str = "alike";
    pub(crate) const COMMENT: &str = "comment";
    pub(crate) const A_RUN_ROUND_IT_STATES_ONE: &str = "a run round it states one";
    pub(crate) const NOT_STATED: &str = "not stated";
    pub(crate) const NONE: &str = "none";
    pub(crate) const OTHER_HOLE: &str = "other hole";
    pub(crate) const OTHER_HOLES: &str = "other holes";
}

/// The wording of `file.rs`.
pub(crate) mod file {
    use std::fmt::Display;

    pub(crate) fn write_in(names: &dyn Display) -> String {
        format!("write {names} in\u{2026}")
    }
    pub(crate) fn opening(path: &dyn Display) -> String {
        format!("opening {path}\u{2026}")
    }
    pub(crate) fn importing(step: &dyn Display) -> String {
        format!("importing {step}\u{2026}")
    }
    pub(crate) const PROGRAM: &str = "program";
    pub(crate) const SHEET: &str = "sheet";
    pub(crate) const PROJECT: &str = "project";
    pub(crate) const STEP: &str = "STEP";
}

/// The wording of `grid.rs`.
pub(crate) mod grid {
    pub(crate) const VIEWS: &str = "views";
    pub(crate) const AUTO: &str = "auto";
    pub(crate) const COPY: &str = "copy";
    pub(crate) const SAVE: &str = "save\u{2026}";
    pub(crate) const SPLIT_OUT: &str = "split out";
}

/// The wording of `hint.rs`.
pub(crate) mod hint {
    pub(crate) const MENU: &str = "menu (File, Edit, View)";
    pub(crate) const UNDO: &str = "take back the last change (Ctrl+Z)";
    pub(crate) const REDO: &str = "put back the change taken back (Ctrl+Y)";
    pub(crate) const PANE: &str = "show or hide this pane";
    pub(crate) const TIMELINE: &str = "show or hide the timeline";
    pub(crate) const FIRST: &str = "to the run's first step (Home)";
    pub(crate) const BACK: &str = "back one step (Left)";
    pub(crate) const PLAY: &str = "play or pause the run (Space)";
    pub(crate) const ON: &str = "on one step (Right)";
    pub(crate) const LAST: &str = "to the run's last step (End)";
    pub(crate) const SPEED: &str = "how fast the run plays; press for the next speed";
    pub(crate) const DRAWING: &str = "show or hide the drawing";
    pub(crate) const PLAIN: &str = "the stock and the drawing in their own colours";
    pub(crate) const TODO: &str = "colour each surface and hole by whether it is cut";
    pub(crate) const LEFTOVER: &str = "colour the stock by how far it stands off the finished part";
    pub(crate) const TODO_COUNT: &str = "open the report, a surface at a time";
    pub(crate) const FIT: &str = "see the whole project (F)";
    pub(crate) const VIEWS: &str = "the views to look from";
    pub(crate) const AUTO: &str =
        "open properties when a statement is selected, close it when none is";
    pub(crate) const SAVE: &str = "write each setup's program to a file (Ctrl+S)";
    pub(crate) const SAVE_SHEET: &str = "write each setup's sheet to a file";
    pub(crate) const COPY: &str = "copy text to the clipboard";
    pub(crate) const SPLIT: &str = "give this tab a pane of its own";
    pub(crate) const ADD: &str = "put a new statement in (+)";
    pub(crate) const DUPLICATE: &str = "write the selected run again (Ctrl+D)";
    pub(crate) const PROPOSE: &str = "propose runs for what is not yet cut";
    pub(crate) const UP: &str = "move it earlier (Alt+Up)";
    pub(crate) const DOWN: &str = "move it later (Alt+Down)";
    pub(crate) const TAKE: &str = "take it out of the project (Del)";
    pub(crate) const EXPAND_ALL: &str = "expand every section in the outline";
    pub(crate) const COLLAPSE_ALL: &str = "collapse every section in the outline";
    pub(crate) const CLEAR_FILTER: &str = "clear the outline filter (Esc)";
    pub(crate) const RETARGET: &str = "pick a different surface in 3D or the outline";
    pub(crate) const INSPECT: &str = "select and inspect this statement";
}

/// The wording of `import.rs`.
pub(crate) mod import {
    use std::fmt::Display;

    /// What is said until something is refused.
    pub(crate) const HELP: &str = "allowance: how far the blank stands past the model in mm, as 2 or 2,bottom=5,x+=10. up: the axis that faces up, or press a flat face of the model. solid: its number, in a file with several.";
    /// What a face pressed offers.
    pub(crate) const FACE_UP: &str = "make this face up";
    pub(crate) fn holds_no_solid_to_be_the(name: &dyn Display) -> String {
        format!("{name} holds no solid to be the part")
    }
    pub(crate) fn holds_no_solid_it_holds_one(name: &dyn Display, asked: &dyn Display) -> String {
        format!("{name} holds no solid {asked}: it holds one, so leave solid empty")
    }
    pub(crate) fn holds_no_solid_say_in_solid(
        name: &dyn Display,
        asked: &dyn Display,
        solids: &dyn Display,
    ) -> String {
        format!("{name} holds no solid {asked}: say in solid which is the part, from 1 to {solids}")
    }
    pub(crate) fn holds_solids_say_in_solid_which(
        name: &dyn Display,
        solids: &dyn Display,
    ) -> String {
        format!("{name} holds {solids} solids: say in solid which is the part, from 1 to {solids}")
    }
    pub(crate) fn reading(name: &dyn Display) -> String {
        format!("reading {name}\u{2026}")
    }
    pub(crate) fn faces_up(id: &dyn Display) -> String {
        format!("{id} faces up")
    }
    pub(crate) const IMPORT_ALLOWANCE: &str = "import allowance";
    pub(crate) const IMPORT_SOLID: &str = "import solid";
    pub(crate) const UP: &str = "up";
    pub(crate) const ALLOWANCE: &str = "allowance";
    pub(crate) const NONE: &str = "none";
    pub(crate) const SOLID: &str = "solid";
    pub(crate) const THE_ONLY_ONE: &str = "the only one";
    pub(crate) const IMPORT: &str = "import\u{2026}";
    pub(crate) const CANCEL: &str = "cancel";
}

/// The wording of `invite.rs`.
pub(crate) mod invite {
    /// What the window says may be dropped on it.
    pub(crate) const DROP: &str = "drop a STEP or .part file here";
    /// What it says while a file is held over it.
    pub(crate) const LET_GO: &str = "let go to open it";
    /// What stands over the projects last opened.
    pub(crate) const RECENT: &str = "recent";
    pub(crate) const OPEN: &str = "open\u{2026}";
    pub(crate) const IMPORT_STEP: &str = "import STEP\u{2026}";
}

/// The wording of `leftover.rs`.
pub(crate) mod leftover {
    use std::fmt::Display;

    /// The word of the switch that colours the stock.
    pub(crate) const WORD: &str = "rest material";
    pub(crate) fn gouged_over_mm(at_size: &dyn Display) -> String {
        format!("gouged, over {at_size} mm")
    }
    pub(crate) fn at_size_within_mm(at_size: &dyn Display) -> String {
        format!("at size, within {at_size} mm")
    }
    pub(crate) fn rest_material_to_mm(thicker: &dyn Display) -> String {
        format!("rest material, to {thicker} mm")
    }
    pub(crate) fn rest_material_to_mm_2(thickest: &dyn Display) -> String {
        format!("rest material, to {thickest} mm")
    }
    pub(crate) fn rest_material_over_mm(thickest: &dyn Display) -> String {
        format!("rest material, over {thickest} mm")
    }
}

/// The wording of `lib.rs`.
pub(crate) mod window {
    use std::fmt::Display;

    pub(crate) fn title(name: &dyn Display) -> String {
        format!("{name} \u{2014} bedev")
    }
    pub(crate) fn copied_to_clipboard(kind: &dyn Display) -> String {
        format!("copied {kind} to clipboard")
    }
    pub(crate) fn wrote(names: &dyn Display) -> String {
        format!("wrote {names}")
    }
    pub(crate) fn frames_a_second_the_longest_wait(
        frames: &dyn Display,
        longest: &dyn Display,
    ) -> String {
        format!("{frames} frames a second, the longest wait {longest:.1} ms")
    }
    pub(crate) const TITLE: &str = "bedev";
    pub(crate) const ADD: &str = "add";
    pub(crate) const DUPLICATE: &str = "duplicate";
    pub(crate) const REST_MATERIAL: &str = "rest material";
    pub(crate) const COUNTING_FRAMES: &str = "counting frames";
    /// What stands where the frames are counted while the window rests
    /// and draws none.
    pub(crate) const ASLEEP: &str = "asleep";
    /// What stands beside it, a step at a time: one `z`, two, three, and
    /// one again.
    pub(crate) fn snoring(step: u32) -> &'static str {
        ["z", "zz", "zzz"][step as usize % 3]
    }
    pub(crate) const ASKING_FOR_THE_GLASS: &str = "asking for the glass";
}

/// The wording of `library.rs`.
pub(crate) mod library {
    use std::fmt::Display;

    /// What is said of a tool kept in the library already.
    pub(crate) const KEPT_AS: &str = "kept in the library as";
    pub(crate) fn kept_as(name: &dyn Display) -> String {
        format!("{KEPT_AS} {name}")
    }
    /// What saves a tool to the library.
    pub(crate) const SAVE_TOOL: &str = "save to library";
    /// What begins saving a run's values as a preset.
    pub(crate) const SAVE_PRESET: &str = "save as preset";
    /// What the properties' part about the library is headed.
    pub(crate) const HEADING: &str = "library";
    /// What stands where a preset's name is typed until it is.
    pub(crate) const NAME: &str = "name";
    /// What saves a preset of the name typed.
    pub(crate) const SAVE: &str = "save";
    /// What stops naming a preset.
    pub(crate) const CANCEL: &str = "cancel";
    /// What is said where the system names no place for the user's settings.
    pub(crate) const NO_PLACE: &str =
        "the system names no place for the library: give one with BEDEV_LIBRARY";
    pub(crate) fn saved_to_the_library(kind: &dyn Display, named: &dyn Display) -> String {
        format!("{kind} {named} saved to the library")
    }
    pub(crate) fn preset_saved_to_the_library(name: &dyn Display) -> String {
        format!("preset {name} saved to the library")
    }
}

/// The wording of `listing.rs`.
pub(crate) mod listing {
    use std::fmt::Display;

    /// What the sheet pane says of a project with no runs.
    pub(crate) const NO_SHEET_YET: &str = "no sheet yet: the project has no runs";
    /// What the sheet pane says until checking has said all a sheet says, in
    /// the core's words for why a sheet waits for it.
    pub(crate) const SHEET_WAITS: &str = "a setup's sheet says what checking found";
    pub(crate) const RUNNING: &str = "checks are still running";
    pub(crate) fn save_g_code_anyway(why: &dyn Display) -> String {
        format!("{why} \u{2014} save G-code anyway?")
    }
    pub(crate) fn sheet_waits_checking_failed() -> String {
        format!("{SHEET_WAITS}: checking failed")
    }
    pub(crate) fn sheet_waits(on: &dyn Display) -> String {
        format!("{SHEET_WAITS}: {on}")
    }
    pub(crate) const REST_MATERIAL: &str = "rest material";
    pub(crate) const SAVE_ANYWAY: &str = "save anyway";
    pub(crate) const CANCEL: &str = "cancel";
    pub(crate) const NO_PROGRAM_YET_THE_PROJECT_HAS: &str =
        "no program yet: the project has no runs";
    pub(crate) const CHECKING_FAILED: &str = "checking failed";
}

/// The wording of `look.rs`.
pub(crate) mod look {
    /// What a colour's role is called in the list of colours: the word
    /// it is remembered by, in the shop's words and with spaces.
    pub(crate) fn role(word: &str) -> String {
        word.replace('-', " ").replace("chosen", "selected")
    }

    pub(crate) const MENU_BUTTON: &str = "menu button";
    pub(crate) const MENU_BAR: &str = "menu bar";
    pub(crate) const DRIFTING: &str = "drifting";
    pub(crate) const THE_THEMES: &str = "the theme's";
    pub(crate) const THEMES: &str = "theme's";
    pub(crate) const THEME: &str = "theme";
    pub(crate) const SURFACE: &str = "surface";
    pub(crate) const ANTIALIASING_3D: &str = "3d antialiasing";
    pub(crate) const UI_SCALE: &str = "ui scale";
    pub(crate) const MENU: &str = "menu";
    pub(crate) const CLOUDS: &str = "clouds";
    pub(crate) const COLOURS: &str = "colours";
}

/// The wording of `menu.rs`.
pub(crate) mod menu {
    use std::fmt::Display;

    pub(crate) fn theme_named(theme_name: &dyn Display) -> String {
        format!("Theme: {theme_name}")
    }
    pub(crate) const FILE: &str = "File";
    pub(crate) const EDIT: &str = "Edit";
    pub(crate) const VIEW: &str = "View";
    pub(crate) const LAYOUT_RESET: &str = "layout reset";
    pub(crate) const OPEN_MARK: &str = "\u{25be}";
    pub(crate) const OPEN: &str = "Open\u{2026}";
    pub(crate) const CTRL_O: &str = "Ctrl+O";
    pub(crate) const NEW: &str = "New\u{2026}";
    pub(crate) const CTRL_N: &str = "Ctrl+N";
    pub(crate) const IMPORT_STEP: &str = "Import STEP\u{2026}";
    pub(crate) const SAVE_PROGRAM: &str = "Save Program\u{2026}";
    pub(crate) const SAVE_SHEET: &str = "Save Sheet\u{2026}";
    pub(crate) const RECENT: &str = "recent";
    pub(crate) const UNDO: &str = "Undo";
    pub(crate) const CTRL_Z: &str = "Ctrl+Z";
    pub(crate) const REDO: &str = "Redo";
    pub(crate) const CTRL_Y: &str = "Ctrl+Y";
    pub(crate) const ADD_STATEMENT: &str = "Add Statement";
    pub(crate) const ADD_KEY: &str = "+";
    pub(crate) const DUPLICATE_RUN: &str = "Duplicate Run";
    pub(crate) const CTRL_D: &str = "Ctrl+D";
    pub(crate) const REMOVE_SELECTED: &str = "Remove Selected";
    pub(crate) const DEL: &str = "Del";
    pub(crate) const FILTER_OUTLINE: &str = "Filter Outline";
    pub(crate) const CTRL_F: &str = "Ctrl+F";
    pub(crate) const PROPOSE_RUNS: &str = "Propose Runs\u{2026}";
    pub(crate) const SURFACE: &str = "Surface";
    pub(crate) const SCALE: &str = "Scale";
    pub(crate) const SHOW_MENU_BAR: &str = "Show Menu Bar";
    pub(crate) const REFERENCE_GRID: &str = "Reference Grid";
    pub(crate) const FRAME_TIMING: &str = "Frame Timing";
    pub(crate) const DISPLAY: &str = "display";
    pub(crate) const PANES: &str = "panes";
    pub(crate) const FIT: &str = "fit";
    pub(crate) const CAMERA: &str = "camera";
    pub(crate) const VIEWS_LAYERS: &str = "Views & Layers";
    pub(crate) const RESET_LAYOUT: &str = "Reset Layout";
    pub(crate) const KEYBOARD_SHORTCUTS: &str = "Keyboard Shortcuts\u{2026}";
    pub(crate) const NEXT_MARK: &str = "\u{25b8}";
    pub(crate) const MENU_BAR: &str = "Menu bar";
    pub(crate) const SHORTCUTS: &str = "Shortcuts";
    pub(crate) const SHORTCUTS_KEY: &str = "?";
    pub(crate) const CTRL_S: &str = "Ctrl+S";
    pub(crate) const THEME: &str = "theme";
    pub(crate) const NEXT: &str = "next \u{25b8}";
}

/// The wording of `outline.rs`.
pub(crate) mod outline {
    use std::fmt::Display;

    /// What is said of a surface or a hole no run is pointed at.
    pub(crate) const UNCUT: &str = "uncut";
    /// What stands over the surfaces and holes no setup reaches.
    pub(crate) const NONE_REACHES: &str = "no setup reaches";
    /// What the buttons that move a run say.
    pub(crate) const UP: &str = "\u{2191}";
    pub(crate) const DOWN: &str = "\u{2193}";
    /// What the button that takes a statement out says.
    pub(crate) const TAKE: &str = "\u{d7}";
    /// Disclosure marks for expanded and collapsed sections.
    pub(crate) const OPEN: &str = "\u{25be}";
    pub(crate) const SHUT: &str = "\u{25b8}";
    pub(crate) fn cut_of(cut: &dyn Display, of: &dyn Display) -> String {
        format!("{cut} / {of} cut")
    }
    pub(crate) const MACHINE_STOCK: &str = "machine & stock";
    pub(crate) const TOOLS: &str = "tools";
    pub(crate) const SETUPS: &str = "setups";
    pub(crate) const SURFACES: &str = "surfaces";
    pub(crate) const RUNS: &str = "runs";
    pub(crate) const GEOMETRY: &str = "geometry";
    pub(crate) const UNITS: &str = "units";
    pub(crate) const MACHINE: &str = "machine";
    pub(crate) const STOCK: &str = "stock";
    pub(crate) const HOLDER: &str = "holder";
    pub(crate) const TOOL: &str = "tool";
    pub(crate) const SETUP: &str = "setup";
    pub(crate) const FIXTURE: &str = "fixture";
    pub(crate) const FRAME: &str = "frame";
    pub(crate) const CURVE: &str = "curve";
    pub(crate) const SURFACE: &str = "surface";
    pub(crate) const RUN: &str = "run";
    pub(crate) const FINDING: &str = "finding";
    pub(crate) const FINDINGS: &str = "findings";
    pub(crate) const TOUCH: &str = "touch";
    pub(crate) const TOUCHES: &str = "touches";
    pub(crate) const FILTER_CTRL_F: &str = "filter\u{2026} (Ctrl+F)";
    pub(crate) const EXPAND_ALL: &str = "expand all";
    pub(crate) const COLLAPSE_ALL: &str = "collapse all";
    pub(crate) const NO_MATCHING_STATEMENTS: &str = "no matching statements";
}

/// The wording of `panes.rs`.
pub(crate) mod panes {
    pub(crate) const OUTLINE: &str = "outline";
    pub(crate) const PROPERTIES: &str = "properties";
    pub(crate) const VIEW_3D: &str = "3D view";
    pub(crate) const TEXT: &str = "text";
    pub(crate) const PROGRAM: &str = "program";
    pub(crate) const LOOK: &str = "look";
    pub(crate) const REPORT: &str = "report";
    pub(crate) const SHEET: &str = "sheet";
}

/// The wording of `play.rs`.
pub(crate) mod play {
    use std::fmt::Display;

    pub(crate) fn tip(x: &dyn Display, y: &dyn Display, z: &dyn Display) -> String {
        format!("tip ({x:.2}, {y:.2}, {z:.2})")
    }
    pub(crate) fn axis(axis: &dyn Display) -> String {
        format!("axis {axis}")
    }
}

/// The wording of `program.rs`.
pub(crate) mod program {
    /// What is said, as loudly as anything, of a program that does not say
    /// what it was written from, in the words `bedev emit` warns of it in.
    pub(crate) const UNSAID: &str =
        "the machine does not state `comment`, so no program says what it was written from";
}

/// The wording of `properties.rs`.
pub(crate) mod properties {
    use std::fmt::Display;

    /// What puts something in: a `+`.
    pub(crate) const PUT: &str = "+";
    /// What takes something out.
    pub(crate) const TAKE: &str = "\u{d7}";
    /// What stands where a field is typed until something is.
    pub(crate) const FIELD: &str = "name=value";
    /// What stands where a curve's first row is typed until something is.
    pub(crate) const ROW: &str = "u v";
    /// What is pressed with several holes chosen to begin a run that drills
    /// them.
    pub(crate) const DRILL_THESE: &str = "+ drill these";
    pub(crate) fn select_the_like_it(n: &dyn Display) -> String {
        format!("select the {n} like it")
    }
    pub(crate) fn run_these(to_lowercase: &dyn Display) -> String {
        format!("+ {to_lowercase} these")
    }
    pub(crate) fn slide_stroke_mm(
        carries: &dyn Display,
        direction: &dyn Display,
        stroke: &dyn Display,
    ) -> String {
        format!("slide \u{b7} {carries} \u{b7} {direction} \u{b7} stroke {stroke:.0} mm")
    }
    pub(crate) fn turn_stroke(
        carries: &dyn Display,
        axis: &dyn Display,
        stroke: &dyn Display,
    ) -> String {
        format!("turn \u{b7} {carries} \u{b7} {axis} \u{b7} stroke {stroke:.0}\u{b0}")
    }
    pub(crate) fn through_mm(x: &dyn Display, y: &dyn Display, z: &dyn Display) -> String {
        format!("through ({x:.1}, {y:.1}, {z:.1}) mm")
    }
    pub(crate) fn long_mm(length: &dyn Display) -> String {
        format!("{length:.3} mm long")
    }
    pub(crate) const INSPECT: &str = "inspect";
    pub(crate) const CLICK_A_SURFACE_IN_3D_OR: &str = "click a surface in 3D or the outline";
    pub(crate) const WALLS: &str = "walls";
    pub(crate) const HOLE: &str = "hole";
    pub(crate) const HOLES: &str = "holes";
    pub(crate) const SURFACE: &str = "surface";
    pub(crate) const SURFACES: &str = "surfaces";
    pub(crate) const STATEMENT: &str = "statement";
    pub(crate) const STATEMENTS: &str = "statements";
    pub(crate) const SELECTED: &str = "selected";
    pub(crate) const RUNS: &str = "runs";
    pub(crate) const EDIT: &str = "edit \u{2192}";
    pub(crate) const ADD_RUN: &str = "+ add run";
    pub(crate) const MACHINE: &str = "machine";
    pub(crate) const SPINDLE: &str = "spindle";
    pub(crate) const OFFSETS: &str = "offsets";
    pub(crate) const KINEMATIC_CHAIN: &str = "kinematic chain";
    pub(crate) const TOOL: &str = "tool";
    pub(crate) const PART: &str = "part";
    pub(crate) const NOTHING_SELECTED: &str = "nothing selected";
    pub(crate) const IN_THE_CUT: &str = "in the cut";
    pub(crate) const DEEPEST: &str = "deepest";
    pub(crate) const WIDEST: &str = "widest";
    pub(crate) const NO_CUT_MEETS_MATERIAL: &str = "no cut meets material";
    pub(crate) const FLUTES: &str = "flutes";
    pub(crate) const TARGET: &str = "TARGET";
    pub(crate) const HOLES_2: &str = "HOLES";
    pub(crate) const CANCEL: &str = "cancel";
    pub(crate) const RETARGET: &str = "retarget";
    pub(crate) const NO_RUN_DRILLS_THIS_HOLE_YET: &str = "no run drills this hole yet";
    pub(crate) const NO_RUN_CUTS_THIS_SURFACE_YET: &str = "no run cuts this surface yet";
    pub(crate) const MACHINE_FILE_NOT_LOADED: &str = "machine file not loaded";
    pub(crate) const OF_CUTS: &str = "of cuts";
    pub(crate) const LONGEST: &str = "longest";
    pub(crate) const KIND: &str = "kind";
}

/// The wording of `proposing.rs`.
pub(crate) mod proposing {
    use std::fmt::Display;

    /// What is pressed to have runs proposed.
    pub(crate) const PROPOSE: &str = "propose runs\u{2026}";
    /// What puts the runs kept in.
    pub(crate) const APPLY: &str = "apply";
    /// What drops what is proposed, or being proposed.
    pub(crate) const CANCEL: &str = "cancel";
    /// What asks for the proposal again, for the text as it now is.
    pub(crate) const AGAIN: &str = "propose again";
    /// What is said over a proposal made for a text the file no longer holds.
    pub(crate) const CHANGED: &str = "the project has changed since these were proposed";
    /// What is said where no runs can be proposed yet, with why.
    pub(crate) fn cannot(why: &dyn Display) -> String {
        format!("no runs can be proposed yet: {why}")
    }
    /// What is said where nothing is proposed and nothing left out.
    pub(crate) const NOTHING: &str = "nothing to propose: every surface and hole is cut";
    /// What stands before what a proposed run leaves standing, as the core
    /// writes it in a proposal's text.
    pub(crate) const LEAVES: &str = "leaves";
    /// What a run kept and one dropped are marked with.
    pub(crate) const KEEP: &str = "\u{2713}";
    pub(crate) const DROPPED: &str = " ";
    /// What stops saying what was put in.
    pub(crate) const DISMISS: &str = "dismiss";
    pub(crate) fn added(runs: &dyn Display) -> String {
        format!("added {runs}")
    }
    pub(crate) fn and_tools(tools: &dyn Display) -> String {
        format!(" and {tools}")
    }
    pub(crate) fn proposed_dropped(dropped: &dyn Display) -> String {
        format!("; {dropped} proposed dropped")
    }
    pub(crate) fn left_out(join: &dyn Display) -> String {
        format!("; left out: {join}")
    }
    pub(crate) fn and_more(more: &dyn Display) -> String {
        format!("; and {more} more")
    }
    pub(crate) fn and_more_rest_material(more: &dyn Display) -> String {
        format!("; and {more} more rest material")
    }
    pub(crate) fn for_scope(scope: &dyn Display) -> String {
        format!("for {scope}")
    }
    pub(crate) fn proposing_s(seconds: &dyn Display) -> String {
        format!("proposing\u{2026} {seconds} s")
    }
    pub(crate) fn kept_of(kept: &dyn Display, runs: &dyn Display) -> String {
        format!("{kept} of {runs}")
    }
    pub(crate) const NOTHING_LEFT_OUT: &str = "; nothing left out";
    pub(crate) const THE_WHOLE_PROJECT: &str = "the whole project";
    pub(crate) const PROPOSE_RUNS: &str = "propose runs";
    pub(crate) const NONE: &str = "none";
    pub(crate) const MATERIAL: &str = "material";
    pub(crate) const ADD: &str = "add";
    pub(crate) const EACH_RUN_IS_PLANNED_BEFORE_IT: &str =
        "each run is planned before it is proposed; the window may be used meanwhile";
    pub(crate) const DROPS_WHAT_COMES: &str = "drops what comes";
    pub(crate) const TOOLS_TO_ADD: &str = "tools to add";
    pub(crate) const NO_RUN_KEPT_USES_IT: &str = "no run kept uses it";
    pub(crate) const RUNS_TO_ADD: &str = "runs to add";
    pub(crate) const LEFT_OUT: &str = "left out";
    pub(crate) const RUN: &str = "run";
    pub(crate) const RUNS: &str = "runs";
    pub(crate) const TOOL: &str = "tool";
    pub(crate) const TOOLS: &str = "tools";
}

/// The wording of `reload.rs`.
pub(crate) mod reload {
    use std::fmt::Display;

    /// What a pane says over what it shows of the project as it was before
    /// the fault the file now has.
    pub(crate) const STALE: &str = "as it was before the fault";
    /// What a pane says over what it shows of a project none of whose texts
    /// has been planned.
    pub(crate) const UNPLANNED: &str = "the runs are not planned";
    pub(crate) fn planning_the_runs_of(done: &dyn Display, of: &dyn Display) -> String {
        format!("planning the runs: {done} of {of}")
    }
}

/// The wording of `report.rs`.
pub(crate) mod report {
    use std::fmt::Display;

    /// The word for cutting that meets no material, as a setup's sheet
    /// heads it.
    pub(crate) const IN_AIR: &str = "in air";
    /// What is said of a run none of whose cutting meets no material, as the
    /// core begins it.
    pub(crate) const NO_AIR: &str = "every cut meets material";
    /// What is said of a surface or a hole that is not cut because no run
    /// is pointed at it.
    pub(crate) const NO_RUN: &str = "no run is pointed at it";
    /// What is said where material is left standing and no place of it is
    /// known.
    pub(crate) const NO_PLACE: &str = "where it stands is not known";
    /// What is said where nothing is left standing.
    pub(crate) const NOTHING_LEFT: &str = "no rest material is on the finished part";
    /// What is said while something is still being measured.
    pub(crate) const MEASURING: &str = "measuring\u{2026}";
    /// What is said while a run is still being checked.
    pub(crate) const CHECKING: &str = "checking\u{2026}";
    pub(crate) fn checked(fineness: &dyn Display) -> String {
        format!("checked: {fineness}")
    }
    pub(crate) fn amount_at_step(amount: &dyn Display, step: &dyn Display) -> String {
        format!("{amount:.3} mm at step {step}")
    }
    pub(crate) fn in_air_of(
        length: &dyn Display,
        length_2: &dyn Display,
        minutes: &dyn Display,
        minutes_2: &dyn Display,
    ) -> String {
        format!("{length:.3} of {length_2:.3} mm, {minutes} of {minutes_2}")
    }
    pub(crate) fn mm_from_step_to_step(
        length: &dyn Display,
        first: &dyn Display,
        last: &dyn Display,
    ) -> String {
        format!("{length:.3} mm, from step {first} to step {last}")
    }
    pub(crate) fn minutes_of(minutes: &dyn Display, minutes_2: &dyn Display) -> String {
        format!("{minutes} of {minutes_2}")
    }
    pub(crate) fn listed_and(join: &dyn Display, last: &dyn Display) -> String {
        format!("{join} and {last}")
    }
    pub(crate) fn the_tool_does_not_state_its(parts: &dyn Display) -> String {
        format!(
            "the tool does not state its {parts}, so whether that touches anything is not judged"
        )
    }
    pub(crate) fn does_not_state_its_so_whether(tool: &dyn Display, parts: &dyn Display) -> String {
        format!(
            "`{tool}` does not state its {parts}, so whether that touches anything is not judged"
        )
    }
    /// What a place's line says where more places on its surface were
    /// left for the same reason.
    pub(crate) fn and_more(said: &dyn Display, more: usize) -> String {
        let places = if more == 1 { "place" } else { "places" };
        format!("{said}, and {more} more {places}")
    }
    /// What a line of several places says with one of them marked.
    pub(crate) fn which_of(said: &dyn Display, which: usize, of: usize) -> String {
        format!("{said} ({which} of {of})")
    }
    pub(crate) fn not_cut(why: &dyn Display) -> String {
        format!("not cut: {why}")
    }
    pub(crate) fn cubic_mm(volume: &dyn Display) -> String {
        format!("{volume:.1} cubic mm")
    }
    pub(crate) const FINDING: &str = "finding";
    pub(crate) const FINDINGS: &str = "findings";
    pub(crate) const TOUCH: &str = "touch";
    pub(crate) const TOUCHES: &str = "touches";
    pub(crate) const REST_MATERIAL: &str = "rest material";
    pub(crate) const IT_MAY_BE_THICKER_WHERE_IT: &str =
        "it may be thicker where it was not measured";
    pub(crate) const RUN: &str = "run";
    pub(crate) const NOT_SAID: &str = "not said";
    pub(crate) const HOLE: &str = "hole";
}

/// The wording of `shortcuts.rs`.
pub(crate) mod shortcuts {
    pub(crate) const FILE: &str = "File";
    pub(crate) const CTRL_O: &str = "Ctrl+O";
    pub(crate) const OPEN_PROJECT: &str = "Open project";
    pub(crate) const CTRL_N: &str = "Ctrl+N";
    pub(crate) const NEW_PROJECT: &str = "New project";
    pub(crate) const CTRL_S: &str = "Ctrl+S";
    pub(crate) const SAVE_PROGRAM: &str = "Save program";
    pub(crate) const EDIT: &str = "Edit";
    pub(crate) const CTRL_Z: &str = "Ctrl+Z";
    pub(crate) const UNDO: &str = "Undo";
    pub(crate) const CTRL_Y: &str = "Ctrl+Y";
    pub(crate) const REDO: &str = "Redo";
    pub(crate) const ADD_STATEMENT: &str = "Add statement";
    pub(crate) const CTRL_D: &str = "Ctrl+D";
    pub(crate) const DUPLICATE_SELECTED_RUN: &str = "Duplicate selected run";
    pub(crate) const DEL: &str = "Del";
    pub(crate) const REMOVE_SELECTED_STATEMENT: &str = "Remove selected statement";
    pub(crate) const ALT_UP_DOWN: &str = "Alt+Up / Down";
    pub(crate) const MOVE_STATEMENT_EARLIER_LATER: &str = "Move statement earlier / later";
    pub(crate) const NAVIGATION: &str = "Navigation";
    pub(crate) const CTRL_F: &str = "Ctrl+F";
    pub(crate) const FILTER_OUTLINE: &str = "Filter outline";
    pub(crate) const UP_DOWN: &str = "Up / Down";
    pub(crate) const SELECT_PREVIOUS_NEXT_STATEMENT: &str = "Select previous / next statement";
    pub(crate) const SHIFT_CLICK: &str = "Shift+Click";
    pub(crate) const MULTI_SELECT_IN_OUTLINE_OR_3D: &str = "Multi-select in outline or 3D view";
    pub(crate) const ESC: &str = "Esc";
    pub(crate) const CLOSE_MENU_CLEAR_FILTER_OR_CLEAR: &str =
        "Close menu, clear filter, or clear selection";
    pub(crate) const F1: &str = "? / F1";
    pub(crate) const SHOW_OR_HIDE_KEYBOARD_SHORTCUTS: &str = "Show or hide keyboard shortcuts";
    pub(crate) const VIEW_AND_PLAYBACK: &str = "3D View & Playback";
    pub(crate) const DRAG: &str = "Drag";
    pub(crate) const ORBIT_CAMERA: &str = "Orbit camera";
    pub(crate) const RIGHT_MID_DRAG: &str = "Right / Mid Drag";
    pub(crate) const PAN_CAMERA: &str = "Pan camera";
    pub(crate) const SCROLL: &str = "Scroll";
    pub(crate) const ZOOM_CAMERA: &str = "Zoom camera";
    pub(crate) const F: &str = "F";
    pub(crate) const FIT_WHOLE_PROJECT_IN_3D_VIEW: &str = "Fit whole project in 3D view";
    pub(crate) const SPACE: &str = "Space";
    pub(crate) const PLAY_OR_PAUSE_RUN: &str = "Play or pause run";
    pub(crate) const LEFT_RIGHT: &str = "Left / Right";
    pub(crate) const STEP_BACKWARD_FORWARD: &str = "Step backward / forward";
    pub(crate) const HOME_END: &str = "Home / End";
    pub(crate) const JUMP_TO_FIRST_LAST_STEP: &str = "Jump to first / last step";
    pub(crate) const KEYBOARD_SHORTCUTS: &str = "Keyboard Shortcuts";
    pub(crate) const ESC_TO_CLOSE: &str = "Esc to close";
    pub(crate) const CLOSE: &str = "\u{d7}";
}

/// The wording of `timeline.rs`.
pub(crate) mod timeline {
    /// What the timeline is called, where it is opened and closed and at its
    /// own left.
    pub(crate) const WORD: &str = "timeline";
    pub(crate) const NO_PROGRAM_YET_THE_PROJECT_HAS: &str =
        "no program yet: the project has no runs";
}

/// The wording of `todo.rs`.
pub(crate) mod todo {
    use std::fmt::Display;

    /// What the switch that shows the part so is called, and the heading
    /// over what it says.
    pub(crate) const WORD: &str = "to do";
    pub(crate) fn cut_of(ut: &dyn Display, all: &dyn Display) -> String {
        format!("{ut} of {all} cut")
    }
    pub(crate) const NOT_CUT: &str = "not cut";
    pub(crate) const REST_MATERIAL: &str = "rest material";
    pub(crate) const CUT: &str = "cut";
}

/// The wording of `topbar.rs`.
pub(crate) mod topbar {
    use std::fmt::Display;

    pub(crate) fn planning(done: &dyn Display, of: &dyn Display) -> String {
        format!("planning {done}/{of}")
    }
    pub(crate) fn no_runs_uncut(uncut: &dyn Display, outline: &dyn Display) -> String {
        format!("0 runs \u{b7} {uncut} {outline}")
    }
    pub(crate) const LEFTOVER: &str = "rest material";
    pub(crate) const UNDO: &str = "undo";
    pub(crate) const REDO: &str = "redo";
    pub(crate) const CLOSE: &str = "\u{d7}";
    pub(crate) const NO_RUNS: &str = "0 runs";
    pub(crate) const FAULT: &str = "fault";
    pub(crate) const UNPLANNED: &str = "unplanned";
    pub(crate) const CHECKING: &str = "checking\u{2026}";
    pub(crate) const CHECK_FAILED: &str = "check failed";
    pub(crate) const CLEAN: &str = "clean";
    /// What the badge says where checking found nothing and the program
    /// is warned of aloud or its turns are not judged.
    pub(crate) const DIRTY: &str = "dirty";
    pub(crate) const NO_PROJECT: &str = "no project";
}

/// The wording of `transport.rs`.
pub(crate) mod transport {
    use std::fmt::Display;

    /// What the transport says while a run's ladder is being made.
    pub(crate) const MAKING: &str = "cutting the stock\u{2026}";
    pub(crate) fn at_line(number: &dyn Display, line: &dyn Display) -> String {
        format!("line {number}: {line}")
    }
    pub(crate) fn at_step(step: &dyn Display, count: &dyn Display) -> String {
        format!("step {step}/{count}")
    }
    pub(crate) fn rapids_played_at_mm_min_no(play: &dyn Display) -> String {
        format!("rapids played at {play} mm/min: no rapid rate is stated")
    }
    pub(crate) const FIRST: &str = "|<";
    pub(crate) const BACK: &str = "<";
    pub(crate) const ON: &str = ">";
    pub(crate) const LAST: &str = ">|";
    pub(crate) const ZERO: &str = "0";
    pub(crate) const PAUSE: &str = "pause";
    pub(crate) const PLAY: &str = "play";
}

/// The wording of `views.rs`.
pub(crate) mod views {
    use std::fmt::Display;

    /// What stands the eye back to where the whole part is in view.
    pub(crate) const FIT: &str = "fit";
    pub(crate) fn view_numbered(n: &dyn Display) -> String {
        format!("view {n}")
    }
    pub(crate) const ISO: &str = "iso";
    pub(crate) const TOP: &str = "top";
    pub(crate) const BOTTOM: &str = "bottom";
    pub(crate) const FRONT: &str = "front";
    pub(crate) const BACK: &str = "back";
    pub(crate) const LEFT: &str = "left";
    pub(crate) const RIGHT: &str = "right";
    pub(crate) const PLAIN: &str = "plain";
    pub(crate) const STOCK: &str = "stock";
    pub(crate) const FINISHED: &str = "finished";
    pub(crate) const PATH: &str = "path";
    pub(crate) const TOOL: &str = "tool";
    pub(crate) const DRAWING: &str = "drawing";
    pub(crate) const FIXTURES: &str = "fixtures";
    pub(crate) const GRID: &str = "grid";
    pub(crate) const SHOW_OR_HIDE_THE_CUT_STOCK: &str = "show or hide the cut stock";
    pub(crate) const SHOW_OR_HIDE_THE_FINISHED_PART: &str = "show or hide the finished part";
    pub(crate) const SHOW_OR_HIDE_THE_TOOLPATH: &str = "show or hide the toolpath";
    pub(crate) const SHOW_OR_HIDE_THE_CUTTING_TOOL: &str = "show or hide the cutting tool";
    pub(crate) const SHOW_OR_HIDE_SURFACES_CURVES_AND: &str =
        "show or hide surfaces, curves, and frames";
    pub(crate) const SHOW_OR_HIDE_FIXTURES_HOLDING_THE: &str =
        "show or hide fixtures holding the part";
    pub(crate) const SHOW_OR_HIDE_THE_XY_REFERENCE: &str = "show or hide the XY reference grid";
    pub(crate) const NORMAL: &str = "normal";
    pub(crate) const NUDGE_HINT: &str = "15";
    pub(crate) const DEGREES: &str = "\u{b0}";
    pub(crate) const NONE_SAVED: &str = "none saved";
    pub(crate) const TAKE: &str = "\u{d7}";
    pub(crate) const NAME_VIEW: &str = "name view\u{2026}";
    pub(crate) const SAVE: &str = "save";
    pub(crate) const DRAG_ORBIT_RIGHT_MIDDLE_SHIFT_PAN: &str =
        "drag orbit \u{b7} right/middle/shift pan";
    pub(crate) const VIEW: &str = "view";
    pub(crate) const NUDGE: &str = "nudge";
    pub(crate) const LAYERS: &str = "layers";
    pub(crate) const SAVED_VIEWS: &str = "saved views";
}

/// The wording of `part.rs`.
pub(crate) mod part {
    pub(crate) const BLANK: &str = "blank";
}

/// The wording of `kit.rs`.
pub(crate) mod kit {
    pub(crate) const NO_PROJECT: &str = "no project";
}

#[cfg(test)]
mod tests {
    use super::shop;

    #[test]
    fn a_word_of_the_file_is_shown_as_the_shops_and_every_other_as_it_is() {
        let fields = [
            ("lift", "clearance"),
            ("chord", "tolerance"),
            ("back", "peck retract"),
            ("sits", "position on table"),
        ];
        for (written, shown) in fields {
            assert_eq!(shop::field(written), shown);
            // The shop's word is no word of the file, so it is shown as
            // it is and never taken for another.
            assert_eq!(shop::field(shown), shown);
        }
        for kept in ["feed", "stepover", "foot_round", "corner_radius", "setup"] {
            assert_eq!(shop::field(kept), kept);
        }
        assert_eq!(shop::kind("Extrude"), "Walls");
        for kept in ["Region", "Edge", "Pocket", "Drill"] {
            assert_eq!(shop::kind(kept), kept);
        }
    }
}
