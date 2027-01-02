# Architecture

## What this is

An app that plots tool paths on a part, simulates the tool running them,
checks the material state, and writes G-code. Computed values are facts.
Choices are explicit inputs in text files. There are no hidden defaults.

## Pipeline

Each stage is a pure function of the stages before it.

| Stage | Crate | In | Out |
|---|---|---|---|
| Import | `bedev-import` (+ `sidecar/`) | STEP file | exact surfaces, face graph, the statements that say the model's surfaces (`docs/IMPORT.md`) |
| Surfaces | `bedev-project`, `bedev-surface` | project text | the part's surfaces, each with the side the tool is on |
| Tool | `bedev-tool` | tool text | revolved profile, flutes, limits |
| Plan | `bedev-ops` | surface, tool, the run's choices, stock, and for a pass along an edge the finished part | `Path` |
| Simulate | `bedev-stock` | stock, tool, `Path` | new stock |
| Verify | `bedev-verify` | target, stock, tool, `Path` | findings |
| Emit | `bedev-machine` | `Path`, machine data | G-code, read back and compared |

Supporting crates: `bedev-math` (portable math), `bedev-geom` (surfaces,
curves, meshes), `bedev-path` (the path type), `bedev-project` (text files),
`bedev-open` (a project worked on from its files), `bedev-cli` (the
binary), `bedev-view` (the window), `bedev-oracle` (reads the previous
engine's programs and compares them with new paths).

## Layers

Dependencies point one way: math, then geom / tool / path, then surface and
stock, then ops and verify, then machine, import and project, then
open, then view, then cli. Nothing below the view depends on the view,
and nothing but the view and the cli on open. `bedev-oracle` stands
to one side: it may depend on any core crate and nothing depends on it.
`cargo xtask layers` enforces the top of this. The window is the `window`
feature of `bedev-cli`, which it has unless it is built with
`--no-default-features`: without it every command but `ui` is built, and
none of the window's graphics.

## Fixed decisions

- **The path is poses.** A `Path` is a list of tool poses, each with a tip
  point and a tool axis, in the part's frame. Three-axis work is the case
  where the axis never changes. G-code is an output, never an intermediate
  form. What is no motion is said beside a path and not in it: the
  spindle's speed and the coolant where a program is written, and where
  the tool waits (`bedev_path::Dwell`), by the step it waits at, which
  planning gives with the path; and where the machine shifts the tool
  by what a wear register holds (`bedev_path::Wear`), by the steps the
  shift comes on and goes off during and the side it is to, about the
  tool's axis.
- **Millimetres inside.** A project written in inches is turned into
  millimetres once, where its text is read, and a program in inches is
  turned once, where it is written. Everything between is millimetres.
- **One frame for the part.** Everything a project draws, its stock and
  every path are in the part's frame, whichever setup a run is cut in. A
  setup says where that frame is on the machine, and only emit uses it:
  poses are turned into the setup's frame as they are written. So the
  stock one setup leaves is the stock the next starts from.
- **No Z level.** Depth is distance along the tool axis. It comes from the
  surface being cut and the incoming stock, plus at most one named offset,
  stock to leave.
- **Engagement is reported, not entered.** A finishing pass has the radial
  engagement the earlier passes left it. Verify computes it and compares it
  with the tool's stated limits.
- **A machine is a data file.** A kinematic chain, axis limits, and a table
  of words. Emit turns poses into axis values by inverse kinematics, then
  reads its own output back through forward kinematics and compares. Nothing
  upstream is ever corrected in emit. Where the machine's words have an arc,
  the chords that lie on one are written as that arc, which is read back
  and held against the poses it stands for. What a program says of itself
  is comments, which `bedev-project` words (`header.rs`) and the machine's
  data says how to write: they change no other line, and are left out
  when the program is read back.
- **Where a program says again what is in force is a setup's choice.**
  `Restate` of `bedev-machine` is one of four places: every line, every
  run, every change of tool, or nowhere. Between two straight moves the
  writer leaves out the word and the joints that are as the move before
  had them, unless every line says all. It tracks only its own moves:
  after any other line the next move is written whole, since what a
  line of the machine's own leaves in force is not known. The reader
  takes a move with no word as made with the word of the move before,
  and only where no other line came between.
- **A setup's sheet says what its program says.** `Project::sheets`
  (`sheet.rs` of `bedev-project`) gives, for each setup's program, what
  is read at the machine before it is run, as typed values: what it was
  written from, as the program's comments say it, the setup, the blank,
  the tools, each run with its time, how much of its cutting meets no
  material where the report says it, and the program's line it begins
  at, and what the run's lines leave out that the lines before them
  said, which the writer itself records (`LeftOut`) as it writes.
  `Sheet::text` writes it, the same bytes for the same project.
- **A program says its steps.** A program is given with how long each
  of its paths takes (`PathTime`, and `Time` for their sum, which are
  said by their `Display`), and with how long each step of each path
  takes (`StepTimes`): a path's time is the sums of its steps', to the
  last bit, with the turn of the part before the path, the moves to its
  first pose that can be timed and the turn that ends the program, which
  are no step of it, held apart. A move no rate
  of the machine's times is not known, and is never nothing. It is given
  too with where each step takes each joint, as the program writes the
  number (`StepJoints`), and as the machine counts it
  (`StepJoints::counted_at`), which is not known of a slide along the
  spindle whose tool states no gauge length, and is as good as not known
  where the setup's place is a stand-in (`Setup::stand_in`).
  `Project::programs` gives them for each setup's
  program and `Project::program_whole` for the whole part's.
- **Stock is a distance field.** The display mesh is extracted from it and
  is never the source of truth.
- **A check says how finely it looked.** The stock's cells say where a
  check looks and the tolerance what it reports. `bedev-project` states
  both (`fineness.rs`): the cells along the blank's longest edge and the
  tolerance. `Project::fineness` gives the cell's size and the tolerance,
  every `Report` carries them, and whatever says what a check found says
  them with it.
- **What planning refuses first can be asked first.** What each path
  generator refuses before it looks at the stock is a function of its
  own, which the generator calls first (`sound.rs` of `bedev-ops`).
  `bedev_project::sound` reads a text and hands every run to them with
  nothing planned, so a text that reads and would stop its runs being
  planned can be refused before it is written; `Project::tools_for` asks
  them of each tool for a kind of run and what it is pointed at, and
  then what proposing asks of a tool it tries, by the same functions
  (`sound.rs` of `bedev-project`): whether it goes where the surface's
  loops let one, and whether a drill's flutes reach as deep as its hole.
  What depends on the stock is still planning's to find.
- **A run its setup does not reach is refused.** Planning knows nothing
  of where a machine reaches, and would plan such a run and take what it cuts from the
  stock, though no program can be written for it. `Project::reached`,
  with the machine, refuses the project by the run's line, its setup and
  what it is pointed at, and `bedev_project::sound` asks it too.
- **A pass in air is left out only where a setup says so.** A path
  generator knows its passes: where the tool comes over a start at the
  height it travels at, comes down, cuts and lifts. `Stock::met_by`
  says which steps of a path meet material, to a tolerance, and with
  `skip=air` on its setup a `Face`, `Pocket` or `Side` run is given
  without the passes none of whose steps do (`air.rs` of `bedev-ops`).
  Nothing is trimmed inside a pass and no pose is put in. With
  `skip=stretches` the steps inside a pass that meet none are left out
  as well, where that is quicker, and a straight step part of which
  meets none is divided there: every pose kept is on the way the pass
  had, and a pose put in is on one of its straight steps, or is moved
  up the tool's axis to the height the pass travels at. A piece of a
  step is asked of the stock by its whole sweep, never at places on it,
  and what is left out is asked again without what else is
  (`Stock::met_without`), so nothing is missed between two pieces. A
  setup that says neither has every pass, so its program is what it was.
- **How a tool comes down and lifts is said once for every path
  generator.** Each lays a way down at the plunge feed from the height
  it travels at, and a lift that does not cut. Where a setup states a
  feed height, `bedev_ops::approached` goes over the finished path of a
  `Face`, `Pocket`, `Side` or `Edge` run, finds those steps by where
  they go, and puts one pose in each way down.
  `Stock::clear_along` says how far down any part of the tool, its
  holder too, is clear of material, by the whole of what it sweeps. The
  steps wear compensation is said of are said of the same poses after.
  With `skip=stretches` the stretches are judged with the same ways
  (`bedev_ops::Approach`). A setup that states none is planned as if
  there were no such thing.
- **A path is of the project's text alone, but for one judgement.**
  Whether a stretch is quicker gone round than cut is judged with the
  machine's rates, where a project is planned for a machine that states
  them (`Project::planned_for`, which `bedev-open` calls wherever it
  opens a project with its machine and wherever it plans one it holds,
  so the command line and the window plan alike): the least rapid rate of its slides and
  the least acceleration any states, handed to `bedev-ops` as two
  numbers (`bedev_ops::Rapid`), since `bedev-ops` knows no machine. So
  the paths of a setup that says `skip=stretches` may change with the
  machine's file, and only those: every other path is the same whatever
  machine the project names, and a project planned for no machine, or
  for one that states no rates, is planned as it ever was. A program
  that holds such paths says so in a comment, and `kept_runs` keeps no
  run of such a setup when the rates change.
- **OpenCascade stays in the sidecar.** A Python process that exchanges
  files. No kernel type crosses into Rust.
- **The window holds no state.** It reads and writes the same project files
  the terminal does.
- **A project's files are worked on in one place.** What the window and
  the terminal both do with a project's files is `bedev-open`'s, which
  draws and prints nothing. The machine a project names is found beside
  the project's file (`machine_file`) and read (`machine_beside`), and
  the two are read together (`open`). The file a setup's program is
  written to is named by `program_name` and its sheet's by `sheet_name`,
  and setups that would share one are refused (`one_file_each`). What is
  written is written whole, every file or none (`write_whole`), and a
  project's text only while its file holds what was read (`replace`).
  So is whatever else is written: a file that is not there is made whole
  with its folder, and only where none is (`create`), as the library's
  file first is; a machine's file is copied beside a project by it
  (`copy_into`), never over another; and what the window remembers is
  written by `write_making`, which makes the folder too.
  A project's file is followed from one look at it to the next
  (`Followed`), and its machine's by what it is stamped
  (`machine_stamp`). `Held` holds the last project that read, with its
  blank and its runs as they were planned: a text read anew is begun
  (`Held::begin`), which refuses a run its setup does not reach, keeps
  the runs `kept_runs` counts and plans the rest one at a time on a
  thread of their own, each handed over as it is planned (`Begun::wait`)
  and none planned once what was begun is let go; with every run planned
  it is held in the place of the one before (`Begun::whole`,
  `Held::hold`). The order of the work of watching the two files is
  `Turns`': the text that is owed is planned, then the project's file is
  looked at, and the machine's only while the project's holds the text
  last read, so a text and a machine saved together are planned once and
  no program is written of the text before. What is done with a text, a
  part and a fault is the work of whoever watches (`Work`). `Checking` measures what checking says of planned runs
  a piece at a time, for as many threads as ask it for the next piece:
  each run's findings, what is left standing, where each run's tool
  above its flutes went, how much of the tool each put in the cut, and
  last how much of every run's cutting meets no material, with what is
  known so far given after each (`SoFar`), and the report a setup's
  sheet is made from once it is whole (`SoFar::report`). A panic in any
  of it is caught where it happened and said as that work having failed
  (`caught`, `Panicked`).
- **Output is deterministic.** The same inputs give the same bytes on
  Windows and Linux. `cargo xtask programs` prints every program of every
  case in `crates/bedev-oracle/cases/`, one for each setup, and CI
  compares what the two print.

## The window

`bedev-view` is the window and `cargo bedev ui [file.part]` opens it.
`--fresh` opens it as it first looked, whatever is remembered, and
neither reads what is remembered nor writes it.

- **The event loop is ours.** `host.rs` makes the window and its graphics
  surface and hands Iced each frame to lay the widgets out and draw them.
  Iced's own event loop is not used, because it cannot make a window whose
  see-through surface a screen capture shows as the screen does.
- **A frame is drawn only when it would differ.** A frame is asked for
  when something happens to the window, when it is handed something from
  another thread, and at the time a widget asks for one; after it come as
  many more as show what it changed. Then the window rests until the next
  thing happens. While what it shows changes with time alone
  (`Window::moving`: solids turning, clouds drifting, a run playing, the
  eye gliding, a notice fading, a ladder or a large part's shapes on
  their way to the graphics card, a proposal waited for) every frame asks
  for the next. The frames a second the window prints are those it drew
  in that second, so few of them while it rests is as it should be. The
  wait it prints is between two frames that follow each other, and for a
  frame after a rest from when it was asked for until it is shown. A
  window that has rested a moment says `asleep` in the strip at its foot
  where it says how its frames come, and is drawn once a second to show
  it (`Window::dozes_at`): those frames are not counted or printed, and
  nothing is waited for by them. Whatever wakes it has the strip say how
  the frames come again.
- **`Window` is three things and a mode.** `project` is what the window
  has of the project and of what is being done to it: what its text gave
  through `bedev-project`, what is asked of its files and the library,
  and what is on its way into its text. `looking` is how it is looked
  at. `frame` is how the frames come and the edge the system puts round
  them. `mode` is what is being done with the project besides showing
  it (`mode.rs`), one thing at a time: nothing, so that a surface pressed
  is chosen; pointing a run at the surface pressed; asking for the face
  a new setup holds up; putting a statement in; having runs proposed or
  looking them over; or saying how a STEP file that was picked is to be
  imported. Each holds what it needs, and nothing of it is kept anywhere
  else. What begins ends what was on, as giving it up would have
  (`Window::end_mode`): nothing is written, what was typed is dropped,
  and what was asked of another thread on its account is wanted no
  longer. One waits under another: a proposal that cannot be made yet
  offers the form that puts a statement in, what it was asked for is
  kept with the form, and it is back when the form is done with. A face
  asked for goes on to the form that puts its setup in. A form whose
  statement is written and not yet planned is no mode: it is kept with
  the change until that is planned, and is put back if it cannot be.
- **The small widgets and the wording are each in one place.** `kit.rs`
  holds the widgets the panes share and the sizes and spacings they are
  laid out by. `words.rs` holds what the window itself says, a module to
  each file that says it: a word is a constant and a sentence a
  function. What a project's files say, what a typed error says of
  itself, the lines printed on the terminal, and the words also written
  in the text the window is remembered by are not in it.
- **The window shows shop words and the files keep theirs.** Where the
  window shows a field's name beside its value, or a statement's kind
  that is not being typed, it shows what `words::shop` gives for the
  file's word: `clearance` for `lift`, `tolerance` for `chord`, `peck
  retract` for `back`, `position on table` for `sits`, `Walls` for
  `Extrude`. The project's text, what is typed into it, and what
  `bedev-project` says are shown in the file's words.
- **What the thread that draws lets go of is freed elsewhere.** A part,
  what checking said of it, the blocks of a ladder, and the shapes and
  room the graphics card held of them are handed, as the window lets go
  of them, to a thread of their own (`away.rs`), which keeps each a
  moment, so that its copy is the last, and then frees it: freeing a
  part takes longer than a frame may.
- **What the thread that draws prints is printed elsewhere.** The lines
  the window prints, its frames a second among them, are handed to a
  thread of their own (`printed.rs`), which prints them in their order,
  and the window waits for the last before it ends: a line written to a
  terminal or a file can wait longer than a frame may.
- **A frame says where its time went.** With `BEDEV_TIMING` set, each
  wait between two frames longer than the milliseconds it holds, or 12,
  is printed with how long each part of the frame before it took, the 3D
  view's share of rendering, and what the window was handed between the
  two (`timing.rs`). A frame after a rest is waited for from when it was
  asked for, and one that is long in being shown before a rest is said
  as it ends.
- **Widgets are Iced's.** Panes, lists and text are Iced widgets built in
  `Window::view` from the window's own values, and they answer with
  messages that `Window::update` takes.
- **Panes are a grid.** `panes.rs` names the kinds of pane and `Window`
  holds them in Iced's `pane_grid`, the 3D view among them, so each can be
  moved and resized. A new kind of pane is one more kind and one function
  that draws it. The kinds are the outline, the properties of the chosen
  statement, the 3D view, the project's text, its program, the look, and
  the report.
- **Panes merge into tabs and can be hidden.** Each place in the grid
  holds tabs, one to a kind of pane, of which the one in front shows. A
  pane dropped on the middle of another is merged into it, a tab pressed
  comes to the front, and `split out` at a pane's top makes the tab in
  front a pane of its own again. A pane's top is dragged by what of it is
  not a tab. The slim top bar holds the app logo menu button (opening
  `File`, `Edit`, and `View` with recent projects, quick display/camera
  controls, layout reset, and keyboard shortcuts, or expanded into an
  inline hover-switching menu bar when toggled on), the file crumb,
  `undo`/`redo`, show/hide toggles for every non-view pane (preserving
  the full arrangement so hidden panes return to their place), and a
  verification status badge that opens the report. The Outline pane
  includes a quick filter (`Ctrl+F`), `?`/`F1` opens the keyboard
  shortcuts reference, and the 3D view carries an interactive XYZ
  orientation triad (`triad.rs`) and optional XY reference grid layer.
  Clicking empty space in the 3D view or pressing Escape clears the
  chosen statement (after dismissing any open overlay, menu, or outline
  filter) and, when `auto` is on in Properties, collapses Properties
  until another statement is chosen. The bottom strip stays clean for
  frame timing, glass status, and transient notices.
- **The look is the user's.** `look.rs` holds which theme the window
  has, whether panes sit on a crisp opaque `solid` surface (default) or
  translucent `glass` with clouds, 3D viewport antialiasing (`4×` MSAA
  or `off`), UI scale (`90%`–`125%`), whether the inline menu bar is
  shown, and the colours the user gave of their own, and the look pane
  changes each. None of it is the project's. On Windows, `chrome.rs`
  subclasses the HWND (`WM_NCCALCSIZE`, `WM_NCHITTEST`) to drop the OS
  titlebar while keeping native Windows 11 rounded corners, drop shadow,
  Aero Snap, resize borders, and Snap Layouts on the maximize button,
  folding flush minimize/maximize/close buttons into the top bar;
  `glass.rs` syncs dark mode and caption colour to the active theme.
  Other platforms keep native decorations.
- **What is looked at is remembered.** `remembered.rs` writes the look,
  which 3D layers are shown, any saved camera views, hidden panes,
  whether Properties auto-collapses, how the panes of a window on a
  project are arranged, and the projects last opened, to a small text,
  `window.txt` in the user's settings, where
  `bedev_project::settings_place` says they are whatever `BEDEV_LIBRARY`
  says, or the file `BEDEV_WINDOW` names, off the thread that draws,
  whenever one of them changes. With them it writes how large the
  window stands and where: `size`, in the units its widgets are laid out
  in, `place`, in pixels on the screens, and `maximized on`. A window
  opens as that text says, and where it stood if enough of it would be
  on a screen there. The text begins with its `version`. It is read a
  line at a time: a line that is damaged is left out and said on the
  terminal, the lines of the arrangement together, and every other line
  is read. A line that begins with a word the build does not know is
  another build's, and is kept and written again as it was, with the
  version that build wrote.
- **A thread that panics says so.** Whatever the window has done off the
  thread that draws is done inside `caught` (of `bedev-open`): reading and
  planning the project, measuring what checking says, writing the
  project's file and the library's, reading the library, making a
  ladder, proposing, and what is asked of a file. A panic there is
  handed over as that work having failed, with what the panic said,
  where a failure of that work is said, and the thread goes on to its
  next piece of work: the watch reads the file when it is next saved.
- **One statement is chosen, and others beside it.** `Window` holds which
  statement of the project is chosen, and every pane shows that one: the
  outline its row, the properties what it says, the text its lines, and
  for a run the program the lines it wrote and the 3D view its stage.
  Choosing in any pane chooses in all. A press with Shift held, in the 3D
  view or the outline, puts a statement among those chosen alongside the
  chosen one, or takes it from them; the chosen one taken out gives its
  place to the first beside it. A press without Shift, and Up and Down,
  choose one again, and Escape none. Every statement chosen is lit in the
  outline and the 3D view, and found again, as the chosen one is, when the
  file is read again. With several chosen, the properties say how many in
  their place: for holes their diameters and the setups that reach every
  one, and `+ drill these`, which opens the add form for a `Drill` with
  their names in `holes` and the setup they all stand by in the outline,
  if they do, in `setup`, and beside it `+ spot these`, `+ tap these`,
  `+ ream these` and `+ bore these`, each where `Project::tools_for`
  says a tool of the project fits them all; for surfaces the setups that
  reach every one.
  Each is listed by its name with `inspect`, which chooses it alone. Which
  are chosen is how the window is looked at, and none of it is
  remembered. The outline groups statements into collapsible
  sections (`Machine & Stock`, `Tools`, `Setups`, `Surfaces`, `Runs`, and
  `Geometry`, which starts collapsed and expands when a frame or curve is
  chosen). `Tools` stands with no tools too, and at its foot `from
  library…` opens the library's tools to put in. The holes are listed with the surfaces, as what a run may be
  pointed at. With a machine read, those are grouped under the setup that
  cuts them, the one the first run pointed at them is cut in, or failing
  that the first that reaches them, and those no setup reaches stand
  last. Each row says how many runs it has or that it is `uncut`, and
  the section's head how many of them are cut. A run in a setup that
  does not reach what it is pointed at cannot be written: its row says
  `not reached`, and it is not counted among the runs that cut. A project
  with such a run is refused where it is read, by `Project::reached`,
  before anything of it is planned, as a run that cannot be planned
  refuses it, and again whenever the machine's file changes: nothing of
  it is cut from the stock, no stage is drawn for it and nothing is
  measured, so nothing is said to be left standing, and the report says
  the core's refusal over what was said of the part before. A run is
  not put in such a setup from the window: one typed at a run's `setup`,
  or filled in for a run to add, is refused under the field by the same
  refusal and nothing is written.
- **What is known of a statement is told beside it.** Where the outline
  is made, off the thread that draws, `facts.rs` tells each statement
  what `Project::surface_facts`, `Project::hole_facts` and
  `Project::comments` say of it, once for each text and again when the
  machine's file changes, so a frame works nothing out. The properties
  show it as a card over a surface's or a hole's fields: the setups that
  reach it, its height and depth below the blank's top, its corners and
  the widest tool that fits them, its walls, and for a hole its diameter,
  depth, bottom and the holes like it, with `choose the N like it` under
  them, which chooses it and them together, and its walls by name with
  `inspect`, which chooses them. Every statement shows the comment
  above it, and a surface or a curve with none of its own the comment
  above what it is made of, where an import writes what it noticed.
- **What is not yet said is said quietly.** A project with no runs says
  how many of what may be cut are uncut in the top bar, one that names no
  machine says it has no program yet in the program's pane, and what an
  import could not say is counted beside the report's heading: each in
  the quiet colour, not the fault's.
- **What can be done is offered where the part is.** While what is chosen
  is a surface, a hole or several holes, and nothing is being put in or
  pointed anew, a strip at the foot of the 3D view names it and offers
  what it may be cut by (`actions.rs`): for a surface or a hole `+` and
  the word of each kind of run whose target field may name it, as
  `Takes::target` says, and for several holes `+ drill these` and what
  the properties offer beside it. Each opens
  the add form as `+ add run` and `+ drill these` do, of that kind of run.
  For any surfaces and holes chosen it offers `propose runs…` for them.
  Beside them `normal` looks down what is chosen's axis.
  What the strip says gives way to what is pressed in it (`short.rs`):
  where the view is narrow, why a surface is not cut is cut short with
  `…`, said whole under the pointer, and every button is whole.
- **Runs are proposed, and looked over before they go in.**
  `propose runs…` under the outline proposes for the whole project, on a
  setup's row and over the surfaces it reaches for what that setup is the
  first to reach, and in the strip over the 3D view and the properties for
  the surfaces and holes chosen (`proposing.rs`). It needs the machine the
  project names and the user's library with tools in it; where either is
  missing it says so, and what to do, in the properties' place.
  `bedev_project::propose` plans what it proposes, so it is asked for on a
  thread of its own, with the seconds it has taken shown and `cancel`,
  which drops what comes. The machine's file is read there. What comes is
  shown in the place of the properties: the tools to add, the runs to add
  under their setups, each with its kind, its targets and its preset and
  a mark that keeps or drops it, and what was left out, each with why in
  a sentence. Under a run stands what the core notes it leaves standing
  (`propose_noted`, `Left`), in the core's sentence after `leaves`;
  pressed, it marks the thickest place, and what the runs kept leave is
  said again once they are put in. A run pressed lights its targets in the 3D view and the
  outline, as choosing them does, and shows its statement in full; what
  was left out, pressed, is chosen, and the eye goes to it (`misfit.rs`):
  to the place the reason is at, which is marked, where the reason is at
  one of its own (`Skipped::place` for a corner, a gap, an overhang or a
  foot round, and for any hole, its mouth; `Touches::at` where a tool
  that was tried went into material), and otherwise to where the whole
  surface is seen, as the 3D view draws it, from along the axis a tool
  cutting it stands along (`Skipped::axis`). Pressed again, the eye is
  back where it was. The tap that does not go into a hole stands at its
  mouth when that is why (`Skip::TapHole`). Where the library's presets name
  materials, one is chosen there and it is proposed again. Nothing is
  written before `apply`, which puts in the runs kept and only the tools
  they use (`Proposal::applied`) as one change, undone as any other, and
  the watcher reads, plans and checks it as any save. Each run's tool is
  the one the proposal says it is cut with (`ProposedRun::tool`), and why
  something was left out is the core's sentence for it. A
  proposal for a text the file no longer holds says so and offers
  `propose again`. What is proposed is how the window looks at a change
  it may make: Escape or `cancel` drops it, and none of it is
  remembered.
- **Properties bridge surfaces, runs and machines.** On a run, the
  properties show its target surface(s) or hole(s) with `inspect` jumps
  and, for single-surface runs, a `retarget` mode that writes the next
  compatible surface picked in the 3D view or outline straight into the
  run's target field. On a surface or `Circle` curve, the properties list
  every run that targets it with `edit ->` jumps and `+ add run`, which
  opens the add-statement form narrowed to compatible run kinds with the
  target field filled in, and `setup` when the facts say only one setup
  reaches it. Under `+` to add an optional field, the
  fields the statement may still take appear as clickable chips, but for
  those `Takes::refuses_given` says what it says leaves no place for. On the
  `machine` statement, the properties show the parsed machine's spindle
  direction, work offsets, and kinematic chain with joint limits and
  rotary pivot, and the 3D view draws any rotary axis as a dashed line in
  the part's frame.
- **A change is written to the file.** A value of the chosen statement is
  typed over in the properties. A field or a row is put into it there,
  typed as it is written in the text, and taken out by the mark that
  shows beside it under the cursor. A curve with no rows yet is given its
  first there too. From the outline a statement is put in, the chosen one
  is taken out or written again under itself, and a run, a setup or a tool
  is moved among those of its kind (`edit.rs`). What is typed is asked of the text, which refuses what
  does not read. Off the thread that draws, `write.rs` asks
  `bedev-project` for the new text, asks of that text what
  `bedev_project::sound` asks, with the machine it names, and puts it in
  the file's place whole, only if the file still holds the text the
  change was made to. The window shows the change when the watcher reads
  the file again, as it shows a save from anywhere else. A change that is
  refused says why, where it was asked for, and writes nothing. So a
  change that reads and would stop a run being planned before the stock
  is looked at, or would have a run in a setup that does not reach what
  it is pointed at, is never in the file: it is refused in the core's
  words, said of the run by what the outline calls it, under what was
  typed, whichever statement the run is. A run the text before was
  refused for already does not stop a change, so such a text can be
  mended a run at a time; each run is asked alone, and a change is
  refused only for a reason no run of the text before was. A change to
  which machine the project names is not asked which setups reach, for it
  puts no run anywhere: what that machine does not reach is said once the
  text is read. Undo and redo put back a text the file has held and are
  not asked. What only planning
  finds, which looks at the stock and goes round the surface, such as a
  tool too wide for its pocket, is still written: when the watcher says
  the run typed in or put in cannot be planned, where the text before
  had no fault, what was typed stands to be typed over again with why
  under it and the text before is put back (`Change::PutBack`), which is
  no change to undo. The file holds such a value until then.
- **Fields that go together are typed together.** Fields a statement has
  all of or none of, as `Takes::together` says, such as a setup's `x` and
  `z`, are put in from `+`, typed over and taken out together, as one
  small form, and written as one change. A value typed over or a field put
  in that would need fields the statement lacks, or leave no place for
  fields it has, as `Takes::needs_given` and `Takes::refuses_given` say,
  first brings those up with it: the ones it needs empty under it to be
  filled in, and the ones with no place emptied, to be taken out unless
  they are typed again. A field left empty there is taken out, and what
  the form says is written whole or not at all.
- **A statement is put in by filling it in.** `add` in the outline, or the
  key `+`, shows the kinds of statement there are in the properties' pane,
  from `bedev_project::TAKES` (`adding.rs`). The one chosen shows the
  fields it needs, and brings in those it may have as they are named. As
  a field changes the reader is asked again, by `Takes::needs_given` and
  `Takes::refuses_given`, what the fields filled in now need and leave
  no place for. A field needed comes in at once, under the one that
  changed, and says it is `needed` where the mark that takes it away
  would stand. A field that is empty goes when it is no longer needed or
  has no place, and one that is filled in and has no place stays, quiet,
  to be refused if it is put in. What has no place is not offered. A
  statement can be typed whole there instead, and then stands under the
  chosen one. One that is filled in stands under the chosen one if that is
  of its kind of line, and otherwise under the last of them. Either way
  what goes in is one statement's text, and why it is refused is said
  beside the field when the fault names one. Up and Down go through what is offered, Tab
  through the fields, Enter puts the statement in and Escape drops it.
- **A value is offered and never filled in.** A field that names something
  offers the names the project has, a field that holds one of a list of
  words offers its words, a setup's offset the offsets of the machine the
  project names, as its file was read where the project was planned, and
  any other the values the project's last statements of that kind have
  there, said to be `used`. A machine is offered the machines' files
  beside the project, and one the person picks elsewhere is copied there,
  never over another of its name. A run's setup is offered only the
  setups that reach what the run is pointed at, where the machine was
  read, and where none does that is said; and what no setup reaches is
  offered no run, in the strip or the properties. A run's tool is offered
  only the tools `Project::tools_for` says a run of its kind may take for
  what it is pointed at, once that is said, and where it may take none
  of the project's, why it may not take the first, as
  `Project::tool_fits` says. One goes into its field only when it is
  taken, and a field left empty is asked for, so no run goes in with a
  value that was not seen. Only the name of a new statement stands filled
  in, as one that is free.
- **A value typed over is offered what the add form offers.** In the
  properties, a value typed over that names something, holds one of a
  list of words or is a setup's offset is offered under it what the add
  form offers for it, by the same code; a number, which stands there
  already, is offered nothing. A machine's file is offered the library's
  machines, written as the add form puts them in, the machines' files
  beside the project, and one picked elsewhere. One pressed is written at
  once, as if typed and Enter pressed, and so brings up what it needs;
  in a field that names several, or among fields typed together, it is
  taken into what is typed and written with the rest. Up and Down go
  through what is offered. A value offered something stays open when it
  loses the keyboard, so that what is offered can be pressed.
- **The library is offered where it is used.** `library.rs` reads the
  user's library (`docs/LIBRARY.md`), at `bedev_project::library_place`,
  off the thread that draws when the window opens and whenever its file
  changes, is made or goes. What it keeps is offered as text that says it
  all, and nothing of it stands in the project but what is put in there.
  The add form for a machine offers the library's machines by their names,
  and one pressed puts in the `machine` line `Library::machine_text`
  writes, its file from the project's folder. The add form for a tool, and
  `from library…`, list the library's tools, each with the name
  `Library::tool_text` gives it beside the project's tools and those
  chosen before it, its kind and diameter, and its note; those pressed
  are put in as one change under the project's last tool, without their
  notes. Opened while a run is chosen, or is being filled in with what it
  is pointed at said, each tool that run may not take says why under it,
  as `Project::tool_fits` says, and may be put in all the same. The add form for a run offers the presets of its kind, and once
  the project declares the tool it names, those `Library::presets_for`
  gives with it; one pressed fills in the fields `Library::preset_fields`
  gives, over what was typed there, to be seen and changed before `add`.
  On a tool's properties `save to library` puts it into the library
  (`Library::add_tool`) under its own name, or the first `T` number free
  there, or says it is `kept in the library as` the tool that is the
  same; on a run's, `save as preset` puts its fields that a preset may
  give (`Preset::may`) into the library under the name typed
  (`Library::add_preset`), for the library's tool where it keeps the
  run's and otherwise for its kind of tool. The library's file is
  written whole off the thread that draws, only while it holds what the
  window read, and made, as `Library::empty` gives it in the project's
  unit, where there is none yet.
  A library that does not read, or is written in another unit, says why
  where it is used, quietly, and holds nothing else up. Each statement
  of it the core read past (`Library::unread`) is said there too, in the
  core's words.
- **What a field holds is the reader's to say.** The fields of each kind,
  what each holds and what a run cuts in come from `bedev_project::TAKES`,
  and where a fault stands from the fault. The window has no list of its
  own of what a field means, and never reads a machine's file.
- **What the window keeps is its own.** What is half typed, and the
  texts it wrote over, which undo puts back and redo after it. A text that
  came from outside the window empties both.
- **A text that reads is shown, planned or not.** When the file's text
  reads and cannot be planned, the outline, the properties and the text
  show that text's statements with the fault, so the value that stops it
  can be changed from the window. The 3D view, the program and the report
  stay those of the last text that planned. A project whose text reads is
  opened before its runs are planned, and whether or not they can be: with
  nothing planned yet the view has the blank and the drawing, and no run
  has a stage or a program.
- **What is not the file's says so.** While the file has a fault, or its
  runs are being planned, every
  pane that shows something of the text before it says so over what it
  shows (`Window::stale`): over the 3D view and under what any other pane
  shows, and a pane is built alike with that said and without, so that
  what it shows keeps its place. A text that does not read is shown in the text
  pane as the file holds it, with the line of the fault lit; the
  statements listed beside it are those of the last text that read.
- **A project is opened from the window.** The strip at the window's
  foot opens a project, makes a new one, imports one from a STEP file, and
  opens again one of the last opened (`file.rs`). Each asks for its file
  with the system's own dialog and does its work on a thread of its own,
  so the window draws while a dialog is open and while the sidecar runs.
  A dialog stands over the window: the window names itself to the system
  only on the thread that draws, so its name is taken there and carried
  to the dialog's thread.
  An import runs what `cargo bedev import` runs, `Sidecar::propose` of
  `bedev-import`, writes the project where the person says, and lists
  what the text could not say of the model in the report pane. The project opened is shown in the place of the one
  that was: the watch is changed to its file (`watch.rs`), what was
  chosen, played, changed and found goes, and how the window is looked at
  stays. What is still to come of the project that was is counted as its
  own and dropped. `BEDEV_DIALOG` names the files the dialogs are to
  give, in the place of the dialogs, for a test that must not show one.
- **An import is asked for before it is run.** Once a STEP file is picked,
  what stands over the strip asks for the allowance, the axis that is up
  and the solid, in the words of `cargo bedev import` and with its
  defaults (`import.rs`). What does not read is refused there before
  anything runs, and so is what the sidecar refuses, with what was typed
  kept to be typed over. It goes when the project is opened.
- **A STEP file is seen before it is imported.** Once it is picked, the
  3D view comes to the front and shows it in the project's place: one
  solid of it as `Sidecar::preview` gives it, asked for on a thread of its
  own (`preview.rs`), shaded inside its blank drawn as glass, as the
  finished part is. Each change to what is asked changes the picture at
  once: the model and its blank are turned as `Preview::turned` turns
  them, the blank is the one `Bounds::with` grows by the allowance last
  typed that reads, and another solid said is asked for afresh, the last
  asked for being the one shown. A file of several solids with none said
  is refused as an import is, and its first is shown. A press on the
  model lights the face under it (`Preview::face_of`) and offers `make
  this face up`, which sets the axis that is up to the one
  `PreviewFace::up` gives; a face that is not flat or leans says why in
  that one's words. What is shown is how the window looks at a file being
  chosen, never the project's: Escape or `cancel` drops it, and the view
  shows the project as it was, from where the window's eye was.
- **Keys are the window's after the widgets.** `host.rs` gives each key
  pressed to the widgets and then to `Window::key`, which answers the keys
  no widget took. While a widget that is typed in has the keyboard no key
  is the window's, whether or not the widget took it.
- **A text draws the lines in sight.** `lines.rs` shows the project's text
  and the program line by line with numbers and syntax colouring derived
  from the active theme, drawing only the lines in sight so a long program
  costs a frame no more than a short one.
- **The host runs what the window asks of its widgets.** After a choice
  `Window::operations` gives Iced operations that scroll the chosen rows
  and lines into sight, and `host.rs` runs them on the widgets before the
  next frame. A pane that comes to the front or is put down elsewhere is
  scrolled back to where it was in the same way.
- **The program comes with the part.** Where the project is planned, off
  the thread that draws, the machine's file is read from beside the
  project's and the program is written (`program.rs`), carrying the
  program line each path step wrote (`Lines::steps`). Clicking a G-code
  move or arc line snaps the 3D playhead to that step, and playback
  highlights and follows the active G-code line. A project with no
  program still shows, with the reason in the program's pane. What the
  core warns of a setup's program (`Program::warnings`) stands over it
  in the core's words, the loudest first: a turned part whose place is
  not said as a fault is, a joint past a limit plainly, and what was not
  judged small and quiet. One that names a run is pressed to choose it.
  The watcher
  looks at the machine's file as it looks at the project's, and when it
  changes, is made or goes, the program is written again for the same
  part. The program's pane writes it to a file where the person says
  (`file.rs`), opening dialogs in the active project's folder, refusing
  while the program is stale, and asking for confirmation if checks are
  still running or reported findings. Beside it the `sheet` pane shows
  the sheet of the setup whose program is shown, as `Project::sheets`
  writes it once checking has said all a sheet says, and writes every
  setup's to a file named as `emit --sheet` names it.
- **What checking says comes after the picture.** A part is handed to the
  window as soon as it is planned. Threads of their own then ask for the
  report a piece at a time (`measure.rs`, by `Checking` of
  `bedev-open`): what each run did that it
  should not have, what is left standing, where each run's tool above its
  flutes went into material, how much of the tool each run put in the
  cut, and last, for all the runs at once, how much of each run's
  cutting meets no material. With that known the setups' sheets are made
  there too. They hand over what is known after each piece (`report.rs`), and
  nothing of a part once another has taken its place, so a change to the
  file never waits for checking. What was said of the runs that a changed
  text leaves as they were is kept and comes with the new part. A run's
  row in the outline counts what was found on it, the properties of a run
  say all of it, and the report pane and a row at the outline's foot say
  what is left standing: under each surface, each place the core says
  stands on it (`Report::stands`) in the core's sentence
  (`Project::stands_said`), pressed to mark the place. Under `in air` the report pane lists the runs
  that cut air, and a run's properties say how much and its longest
  stretch; either, pressed, puts the playhead on that stretch's first
  step. How finely the check looked (`Report::fineness`)
  comes with the first piece: the report pane says it first, and the
  badge says it under the pointer once it says what was found. That row stands over `add`, `duplicate` and
  `propose runs…`, which stand last in the outline's pane, so that they
  keep their place as it and what else is said there come and go.
- **A place is marked.** What checking found at a point is pressed to be
  shown there: the 3D view draws a marker at the point, as large in the
  picture wherever it stands and seen through everything, and what was
  found at a step of a run moves the playhead to that step. A place that
  is not in sight is glided to (`sight.rs`): one outside the picture from
  where the whole part and the place are both seen, looking the same way,
  and one behind the finished part from the nearest way to look that the
  part does not stand in, which a job looks for. One in sight leaves the
  eye alone. Pressed again the mark goes, and the eye goes back to where
  it was unless it was moved since. What is marked is how the window is
  looked at, and goes when the file is read again.
- **Colours are one palette.** `palette.rs` holds every colour the window
  draws, widgets and 3D view alike, as one value on `Window`. A shape says
  what it is, not what colour it has. Each colour has a role, which is the
  word it goes by.
- **A palette is made from a theme.** `theme.rs` holds the themes, each a
  few colours as an editor's theme names them, and `Palette::of` gives
  every role its colour from one, so the whole window changes together.
  A colour of the user's own then stands in the place of its role's.
- **Clouds are behind the panes.** `clouds.rs` draws them under every
  widget with one triangle that covers the window, each pixel worked out
  on the graphics card from the theme's colours and the time, so they cost
  the processor nothing. Where they are thin the glass shows through.
- **The 3D view is one shader widget.** It draws shapes (`scene.rs`):
  triangles lit by their normals, or lines. Shapes are handed to the
  graphics card once and a frame says which of them it shows, where, and
  from what eye. A line is drawn as a strip that faces the eye, as many
  pixels wide as the frame says, so what is chosen and what cuts is drawn
  wider than the rest. `part.rs` makes a project's shapes from what
  `bedev-project` planned. A large part's shapes are handed over a piece to
  a frame, and the picture before stays until they all are.
- **The 3D view's eye, views and layers.** `views.rs` holds where the eye
  looks (`Aim`: orbit, zoom, and pan in the stage's held frame), the
  independent layer toggles (`stock`, `finished`, `path`, `tool`,
  `drawing`, `fixtures`), the
  orbit nudge increment in degrees, and any named custom views. Left-drag
  turns the eye, right-drag, middle-drag or Shift+left-drag pans it, and
  the wheel brings it nearer. `views` in the 3D view's top bar opens an
  overlay with named views (`iso`, `top`, `bottom`, `front`, `back`,
  `left`, `right`), `normal` (looking straight down the chosen
  statement's or playhead's tool axis), directional orbit nudges with a
  configurable degree step, layer switches, and saved custom views.
  Jumping to a view or nudging eases smoothly over a short transition
  that cancels immediately on pointer input. Hovering a drawing item
  shows a tooltip naming it, and the transport bar shows the playhead's
  live tip coordinates and tool axis, and on a machine with joints that
  turn, what the program takes each to at the step last passed
  (`StepJoints::at`) and, on a bar from the joint's `min` to its `max`
  (`travel.rs`), where the playhead has it, between two steps as far
  between their values, and how far the whole program takes it
  (`Program::reached`). The bar's mark warms over the last tenth of the
  travel, evenly, to the colour of a fault at the limit. A slide has no bar: its limits are counted as
  the machine counts them and a step's value from the work offset.
- **What holds the part is drawn where the core says it stands.**
  `fixtures.rs` makes each fixture's faces and edges of the solid
  `Setup::solids` gives, in the part's frame, and `part.rs` gives each
  stage those of its run's setup, the blank those of the setup the first
  run is cut in. They are drawn seen through, with their edges over
  them, while the `fixtures` layer is shown, which is not remembered: a
  window opens with it on. A fixture that is chosen, and those of a
  setup that is, are drawn whatever the layer and the stage, the chosen
  one's edges lit. The outline lists each fixture under the setup it is
  of, and a touch of one is said by its name (`Project::touch_said`).
- **A program is seen as time.** `timeline.rs` draws the program of the
  setup shown along the window's bottom: each run a block as wide as
  `Program::times` says it takes, coloured by its tool, the tool changes
  between, and one bar that is dragged to any run and step. Every time
  is the core's, said as the core says it (`clock`, and the `Display` of
  a `PathTime`). What the core does not time has no width: a run of a
  machine with no `rapid_rate` is as wide as its cutting, and a tool
  change with no `tool_change_time` is a hollow mark of one fixed width.
  A run is played by the time the core gives each of its steps
  (`Program::step_times`, `play.rs`), a wait at the step it is made at,
  and where the core does not time a move that does not cut, the
  transport says the rate it is played at. The turn of the part before a
  run and the turn that ends the program, which a run's time counts and
  which are no step of it, are the lead and the tail of its block and
  stand lower than the rest, so the bar is at the run's first step where
  the lead ends and at its last where the tail begins. Every stretch of
  a run's cutting that meets no material (`AirStretches::stretches`,
  asked with `Project::air_from` so that the runs that are what they
  were are not measured again) is washed out in its block between the
  times its steps are played at, and the line over the bar says how
  long the run cuts air.
- **The part is seen as it is held.** A stage with a run is drawn as the
  run's setup holds the part, the machine's Z up, so choosing a run of
  another setup turns it.
- **The drawing is shown with the stock.** `drawing.rs` makes shapes of
  the project's frames, curves and surfaces, as `Project::frames`,
  `Project::curves` and `Project::surfaces` give them, where the rest of
  the part is made. A region's islands, the curves `Surface::less`
  names, are drawn with its loop and left out of what is filled, so a
  press inside one is not a press on the region and a press on its side
  is one on its curve while that is drawn. What a run may be pointed at, the surfaces and the
  holes, is always drawn, and a surface or hole no run is pointed at more
  quietly than one a run is. A frame, or a curve that is no hole, is drawn
  only while the outline's `Geometry` is open, or while it is chosen or is
  what the chosen statement is made of or drawn in (`Drawing::brings`). The
  3D view draws each faintly through the stock and in full where nothing
  hides it, every chosen statement's lit, and the view's top hides them
  all. A press on one chooses its statement, and with Shift held chooses
  it alongside, where a press on nothing does nothing: `Drawing::pick` finds what
  is drawn under the cursor from the same shapes and the same eye the
  frame is drawn with, on the processor, where it is tested without a
  graphics card. A face is drawn over the whole of its loop but is under
  the cursor only where the part is: where the finished part, as
  `Project::finished` says, is neither just in front of it nor just
  behind it, as over the opening of a pocket, the cursor looks through it
  to what is behind. The face nearest the eye is picked, unless a line
  stands clearly in front of it; with no face there, the nearest line. What is
  found on a hole's walls, round walls with the tool inside them on a
  hole's circle, is the hole while it is drawn, for a hole is what a press
  in one means, and choosing a hole lights its walls with it. While a run
  is pointed anew at what the walls may be and the hole may not, a press
  on the hole is one on its walls. A press
  that moves is a drag, which turns the eye, or with Shift held moves it.
- **The finished part is shown inside the stock.** The `finished` layer
  draws the finished part as a solid, as `Project::finished_surface`
  gives it over the cells of the blank, and while it is shown the stock
  around it is drawn as glass, so that what is still to come off shows.
  On a project with no runs it is shown until the layer is switched, and
  on one with runs only once it is switched on; once switched, it is
  remembered. It is made where the part is, off the thread that draws,
  after the part is handed over, and only while it may be shown, for
  making it takes every core: the window shows the part at once and the
  finished part when it comes (`Update::Finished`), the same part with
  one shape more. It is kept while the text of the units, the stock and
  the frames, curves and surfaces is what it was, so a change to a run or
  a tool does not make it again.
- **A tool stands on the path.** `revolved.rs` turns a tool's outline, as
  `bedev_tool::Silhouette` gives it, about its axis into triangles: what
  cuts, the neck and shank, and the holder, each a shape with a role of its
  own. The shapes are made once in the tool's own frame, and a frame of the
  3D view says where they stand: the tip at the pose's tip, along the
  pose's axis, whichever way that points.
- **A run is played.** `play.rs` holds the playhead: where along the path
  of the stage's run the 3D view is looking, counted in steps, and whether
  it is moving. Time passes at the run's feeds, and at one stated rate for
  repositions, since neither a path nor a machine's file gives one. Between
  two steps the tool is where `bedev_project::between` says. The playhead
  is how the window is looked at: a run is first looked at from its end, a
  project read again keeps the playhead on a path that is what it was, and
  none of it is remembered. Under the 3D view stands what plays it, and
  Space, Left, Right, Home and End do the same when the 3D view is the pane
  last pressed.
- **Playing changes what a frame says, not what the card holds.** A path's
  moves are two shapes, and a frame says how many of each are done and
  draws the rest faintly, through the stock; the move the tool is in is
  one segment placed twice.
- **The stock is shown part of the way through.** `ladder.rs` makes, off
  the thread that draws and when a run is first played, the stock's
  surface at up to 64 moments spread through the run's time, each cut from
  the one before by `bedev_project::through`. A surface is kept in blocks,
  and blocks the tool did not reach between two moments are one shape for
  both. The 3D view shows the last of them at or before the playhead, and
  the tool runs ahead of it until the next. They are handed to the
  graphics card a few at a time, kept while the run is what it was, and
  let go when a project read again has changed it.
- **What flows in.** `Project::read`, `Project::statements`,
  `Project::plan`, `Project::plan_from`, `Project::report_from`,
  `Project::program`, `Project::program_lines`,
  `Project::finished_surface`,
  `bedev_project::machine`, `bedev_project::through` and
  `bedev_project::between`, and from `bedev-open` the project's files
  read and followed, its runs planned one at a time and what checking
  says of them measured in pieces, on the window's own threads. The
  window calls nothing below `bedev-project` to compute anything; it
  reads the types they return. Each of
  `Project::statements` says what its statement says, value by value, with
  the bytes of the text each value stands on, and `Project::statement`
  finds the statement of a run or of anything else declared. `Line::word`
  is the word a kind of statement begins with. `Cut::word` and
  `Cut::surface` say what kind of run a run is and which surface it cuts,
  whatever kinds there are. A run that drills cuts no surface:
  `Cut::holes` says which curves it drills, and `Project::cut_names` the
  names of what any run is pointed at. `TAKES` lists what every kind of
  statement is written with, and `Takes::begun` begins one.
  `Takes::needs_given` and `Takes::refuses_given` say which fields a
  statement needs and has no place for given what its others say, of the
  project read from the text shown, which is kept with that text, and
  `Takes::together` which go together.
  `Library::read` reads the user's library, `library_place` says where it
  is, `settings_place` where the user's settings are, `propose` proposes
  runs from the library, and `Library::machine_text`, `Library::tool_text`,
  `Library::presets_for`, `Library::preset_fields` and `Preset::may` say
  what of it a project is given.
  `Project::comments` holds the comment written right above each
  statement. `Project::surface_facts` and `Project::hole_facts` tell what
  the text says of a surface or of a `Circle` curve, worked out: where it
  stands along its axis and below the blank's top, which setups reach it
  on a machine, the corners of its loops a tool goes into, the narrowest
  gap between its loops a tool goes through, whether a run round it
  states a `chord`, how walls are finished, and for a hole its
  depth, its bottom and the holes like it.
- **What is kept.** When the text changes, `kept_runs` counts the leading
  runs that are still what they were, whose paths `Project::plan_from`
  keeps, and `kept_findings` the ones whose reports
  `Project::report_from` keeps.
- **A turn between runs is the machine's to say.** A program gives the
  turn written before each of its runs and the one that ends it as an
  `Orbit`: the poses the tool has while the part turns, where the
  machine states `orbit_at`, or why there are none. It gives the moves of
  the tool to each run's first pose and from its last the same way, as
  `Repositions`. A report knows no machine, so `Project::turn_touches`
  follows them all against the setup's fixtures for one program, and `Project::turn_touch_said` says each
  touch. The window asks for them where it writes a part's programs,
  off the thread that draws, and counts each with the touches of the
  run it is of. What could not be followed is a `Warning` of the program:
  `Turns`, `Moves` where only the tool's moves are not, and `MoveOrder`;
  and for what begins it, made from where the joints are not known to
  stand, `FirstTurn` or, where nothing turns, `FirstMove`.
- **A report is asked for in parts.** `Project::report` gives, for each
  run, its findings, how much of the tool it put in the cut, where the
  tool above its flutes went into material and where any part of it
  went into a fixture of the run's setup, and for the project what is
  left standing: how much (`Report::leftover`), and each place found
  with the surface it stands on, how thick it stands along that
  surface's normal and why it was left (`Report::stands`), which
  `Project::left_said` says in lines. `Checks` says which of those to
  make, and
  `Project::report_from` makes the ones a report given back to it lacks,
  so each part can be shown as soon as it is known. A report of the
  first paths alone goes no further than they do, which is how one run
  is reported at a time. `Project::air_of` gives one run's air with
  every stretch of it, of which a report holds the longest, and
  `Project::air_from` every run's, keeping those of the first runs that
  are what they were, as `kept_runs` counts them. A part of the tool
  that goes into one thing on steps that follow one another is one
  touch for each step, and `BodyChecked::stretches` gathers them: the
  first and last step and the deepest touch, which
  `Project::touches_said` says in one sentence.
- **Many points at once.** `Project::finished_each` says how far each of
  many points stands off the finished part, as `Project::finished` says
  it of one, side by side: what colours every vertex a stock is drawn
  with.
- **A direction faced.** `bedev_project::facing` says how a part is
  turned on a machine so that a direction of it can face the spindle: a
  setup's `x` and `z`, and where the machine's joints that turn then
  stand. The part is turned no more than those joints leave to do.
- **What flows out.** The project's text, to its file. `bedev_project::set`
  writes one value of one statement anew, and `set_fields` several
  fields of one statement in one change. `insert_field` and
  `remove_field` put a field into a statement's bracket and take one out,
  `insert_row` and `remove_row` a row. `insert_before`, `insert_after`
  and `remove_statement` put a whole statement in and take one out,
  `remove_setup` takes a setup out with the fixtures that name it, and
  `move_before` and `move_after` move one statement's lines. Each takes
  the project's text and gives the new text, the rest of it byte for
  byte but for an old word, which is written as the word that took its
  place, or refuses a change whose result does not read, by the line of
  the text it was given: the one still in the file.
  `Proposal::applied` puts proposed tools and runs in as one change. The library's
  text, to its file: `Library::add_tool` and `Library::add_preset` give
  its new text in the same way.

## Project text

A project is a `.part` file. `docs/PART.md` says what one holds. It names
its machine's `.machine` file, which `docs/MACHINE.md` describes.

Each text may say its version, in a `version` line, and one that says
none is of the first. A text of a later version than a build reads is
refused whole (`Fault::Newer`). A word given a new name is still read
under its old one: each format keeps its old words in one table, `OLD`
in `read.rs`, `machine.rs` and `library.rs`, and the statements are cut
with the old words read as the new (`text.rs`) before anything is
understood, so nothing else knows a word was ever another.

A library is the user's own text of machines, tools and presets, kept
beside the window's settings. `docs/LIBRARY.md` says what one holds. A
project never names it and nothing that plans reads it: what it holds is
given to a project as text.
`bedev_project::propose` proposes the tools and runs that cut what no run
of a project cuts yet, from a library, as text to be read before it is put
in, with every surface and hole it leaves out and why (`Skipped`), and
after why the tool that came nearest, where every tool fails one test. It
gives besides where each is in the part's frame, and where a tool that
touched above its flutes stood (`Touches`), neither of which its text
says; `Proposal::applied` puts it into the project's text as one change.

## Testing

- **Invariants first**: no cut past the target beyond tolerance, emitted
  G-code reads back to the same poses, stock never grows, same input gives
  same output.
- **Fast tests** run for affected crates on every change.
- **Slow tests** (`#[ignore = "slow"]`) run nightly.
- **The oracle** (`oracle/`) holds projects and G-code from the previous
  engine. `cargo xtask oracle [name]` compares it by meaning, as poses
  within tolerance, on demand. It is evidence, not a gate: a difference is
  a question, and it never runs in a required check. See `oracle/README.md`.

## Glossary

The words the code and these docs use. Keep to them. A new one is the
owner's to give.

### The part and its text

| Term | Meaning |
|---|---|
| Project | One part and everything said about cutting it: a `.part` file. |
| Statement | One thing a project's text says, on a line or in a bracket that runs over several. |
| Blank | The stock before any path. |
| Stock | The material that remains. It starts as the blank and each path leaves a new one. |
| Setup | How the part is held on the machine for a group of paths: its work offset, where its origin sits, and how it is turned. Its frame has the part's origin and the machine's directions. |
| Fixture | A solid that holds the part in a setup, or stands by it there, in the setup's frame. It is no stock: nothing cuts it, and a tool that touches it is a finding. |
| Frame | A plane to draw in: a point, the normal a tool stands along, and one direction across. |
| Loop | A closed curve whose sides are straight lines or arcs, drawn in a frame. |
| Surface | A face of the finished part. A path is pointed at surfaces, and the tool is on the side a surface's normal points to. There are no kinds of feature. |
| Region | The flat surface inside a loop, less its islands. |
| Island | A loop drawn inside a region's loop and left out of the region. What stands there is kept, and its sides are walls. |
| Extrude | The surface a loop makes when it is carried along its frame's normal between two heights: the walls of a pocket, with the tool inside the loop, or of a boss, with the tool outside it. The walls of a hole are those of its circle, with the tool inside. The space on the tool's side of walls may be bounded by other loops: those that stand in it, and for a boss the loop it stands inside. |
| Ruled | The surface between two loops in parallel frames, the high one above the low one, with as many pieces of the same kinds in the same order: each point a share of the way along a piece of the low loop is joined by a straight line, a ruling, to the point the same share of the way along the same piece of the high loop. Walls that lean, and may lean differently round their loop, with the tool inside or outside them. |
| Ruling | One of the straight lines of a ruled surface, from its low loop to its high loop. A tool laid along one cuts the surface with its side. |
| Hole | A circle drilled down its frame's normal. Its mouth is the circle, on the frame's plane. A hole is as wide as it is drilled: one a narrower drill opens for a reamer or a boring bar is a circle of its own at the same centre, and a tapped hole is the circle its tap goes into, which states its thread, the thread's own diameter and its pitch, with `thread=`. |
| Thread | What a tap cuts into the walls of a hole. It is no shape of the part or of the stock: nothing draws it or checks it. |
| Pitch | How far a tap goes along its axis in one turn of the spindle. |
| Point | The cone at a drill's end, and the cone it leaves under a hole that does not go through; and that cone's angle, between the drill's lips. |
| Chamfer | A flat at 45 degrees in place of the sharp edge at the high end of walls; and its width. |
| Round | A convex quarter-round in place of the sharp edge at the high end of walls; and its radius. |
| Foot round | A concave quarter-round in the corner between walls and the plane of their low end; and its radius. The walls state it, and every surface on that plane keeps it. |
| Corner radius | The radius of the round between an end mill's flat end and its side. |
| Floor | A region whose edges are walls or open: what a pocket is cut down to. |
| Open edge | An edge of a floor with no stock beyond it, anywhere along it, when the run starts. The tool crosses it, and comes in over it from the air. The stock says which edges are open, not the text. |
| Wall | Standing material at a surface's edge, which the tool's side may touch and its centre stays a radius from. An extrude is walls and nothing else. |
| Finished part | The blank less everything on the tool's side of every surface. Paths are checked against it. |
| Holder | What grips a tool's shank and goes into the spindle. It states its length from the gauge line to its nose face, its bore, how much shank it must grip, the shanks it takes, and its outside as it is drawn. |
| Seated | How far a tool's shank is in its holder's bore. How far the tool stands out and its gauge length are worked out from it, the tool's overall length and the holder's length. |
| Library | The user's own text of machines, tools and presets, kept from one project to the next. A project never names it. |
| Tools from makers | A text of tools a maker sells in the one form the app accepts, each row naming the source it came from. Every row is checked, and one that is unfit is left out. |
| Preset | Values for a run's choices kept in a library, for one kind of run and a tool or a kind of tool, to be written into a run. |
| Material | What a preset is for, as the user names it. Nothing reads it but the user. |

### Paths

| Term | Meaning |
|---|---|
| Run | One path a project asks for, with every choice it is cut with. |
| Path | The poses a tool goes through for one run, in the part's frame. |
| Pose | Tool tip point plus tool axis, in the part's frame. |
| Step | One pose of a path and the motion that arrives at it. |
| Cut | A step that moves at a feed and is meant to remove material. |
| Reposition | A move that does not cut. |
| Contact | Which part of the tool meets the surface: tip, face or flank. |
| Pass | One stretch of a path that cuts without lifting. |
| Spot, Tap, Ream, Bore | The kinds of run that go down a hole's axis besides `Drill`: the cone of a tool taken a little way in, before drilling or to chamfer the mouth, a thread cut by a tap fed its pitch for each turn, and the walls finished by a reamer or by a boring bar, fed in and fed out. |
| Spot | A shallow cone cut on a hole's axis; and the run that cuts it. |
| Dwell | A wait at a step of a path, the spindle turning; and how long, in seconds. |
| Face, Pocket, Side, Edge, Drill | The kinds of run: a region cut down to past its edges, a region cleared between its walls and out to its open edges, walls cut with the tool's flank in a pass round them at each level, from beside the stock where the tool is a cutter on a neck and the part may stand over them, and ruled walls with the tool's side laid along their rulings, the edge at the high end of walls broken by a chamfer or a round in one pass along it, and holes drilled down their axes. |
| Depth | How far below its mouth a hole is drilled at its full diameter, along its axis. The point goes deeper. For a tool that goes down a hole and has no point to go deeper, and for a spot, how far below the mouth its tip goes. |
| Peck | The most a drill goes deeper at a time before it comes right out; and one such bite. The bites of a hole are evenly deep. |
| Back | How far above where it left off a drill comes back down to, not at a feed, before it feeds again. |
| Stepover | The most that neighbouring passes may lie apart; and for walls, the most the tool takes across at a time, going round farther from them first. |
| Width | How far from walls the stock stands that a `Side` run with a stepover walks in through. Not stated, it is read from the stock. |
| Spring pass | The pass at the walls gone round again at the same place, taking nothing further but what the tool sprang away from; and how many times. |
| Stepdown | The most a run takes along the tool axis in one level. |
| Level | One height a run cuts at, and all it cuts there. What stands is cut in levels from the top down, evenly deep, the last at the surface or the stock to leave short of it. |
| Chord | A straight move that stands for part of an arc. A run that goes round corners states how far its chords may lie from the arc. |
| Plunge | The feed coming down along the tool axis; and the entry that comes straight down. |
| Feed height | How far above material, along the tool axis, the plunge feed begins where the tool does not come all the way down at it. |
| Fast feed | The feed of the ways down and up through air: down to the feed height, and the lift. |
| Entry | How the tool of a pocket, or of a pass round walls, comes down into material at each level: a plunge, a ramp or a helix. In air it comes straight down whatever the entry. |
| Ramp | An entry that goes down along the loop about to be cut, in whole laps; and the steepest an entry may go, in degrees from the surface's plane. |
| Helix | An entry that goes down a circle beside a loop's start, in whole laps; and that circle's diameter. |
| Lead | A straight cut that brings the tool to a pass's start from off the walls, and takes it away again; and its length. |
| Lift | How far above the stock's top, along the tool axis, the tool travels between cuts. A drill comes out to it between pecks. |
| Climb, conventional | Which way the cutting edge meets the material: entering at full chip and leaving at none, or the reverse. |
| Stock to leave | Material deliberately left on a surface for a later path: how far short of the surface a run stops. A run states it apart for each thing it cuts: on a floor, a flat region the tool stands square to; on walls that stand square to a floor; and on what is neither, as walls that lean. A run has only the words for what it cuts. |
| Wear compensation | A shift of the tool to one side of the way it goes, made by the machine, by the length the operator enters in a register of the tool's: nothing until they enter one. The poses are where the tool's axis goes with nothing entered. It brings walls to size without the program being written again. |

### Proposing

| Term | Meaning |
|---|---|
| Place | Where a surface or a hole that no run is proposed for is, in the part's frame: the centre of a hole's mouth, or a point of the surface chosen by why it is left out. |
| Nearest | Of the tools that all fail the one test something is left out for, the one that fails it by least: the tool that came nearest to cutting it. |
| Stood | Where a tool was when it touched what it should not above its flutes: of the two poses the step it went deepest on goes between, the one whose tip is lower. |

### Checking

| Term | Meaning |
|---|---|
| Finding | Something a path did that it should not have. |
| Gouge | Material the finished part keeps, removed. |
| Rest material | Material the finished part does not keep, still on it after the last run. |
| Plinth | Rest material at the foot of walls, left by a run that leaves stock on the walls beside a floor or on the floor under walls. |
| Tolerance | The depth below which nothing is reported. Stated by the caller. |

### The machine and its program

| Term | Meaning |
|---|---|
| Machine | A `.machine` file: joints, their limits, the direction the spindle holds the tool along, and a table of words. |
| Joint | One thing of a machine that moves: a slide along a line, or a turn about one. It carries the tool or the part. |
| Work offset | The machine's word for where a setup's origin is. |
| Orbit | A turn of the part that is no step of a path: the one written before a path, and the one that ends a program. Where a machine's slides stand for it is what its file says with `orbit_at`, the place its author holds safe for the part to turn at. |
| Program | The G-code written for a project's runs on one machine: one for each setup, as `cargo bedev emit` writes them, or one for the whole part that stops between setups, as the window shows it. |
| Arc | A move round part of a circle, written in a program in place of the chords that lie on it, on a machine whose words have one. |
| Cycle | One line of a program that stands for the steps of a path at one hole: across to it, fed down it and out again. It is the machine's own, written in place of those steps on a machine whose words have one, and read back as them. |
| Helix | An arc during which the slide that is not of its plane moves evenly. |
| Spindle swap | Putting a different tool in the spindle during a program. |
| Tool replacement | Retiring a worn tool for a fresh one of the same kind. |
| Tool substitution | Using a different tool definition for the same job. |

### The window

| Term | Meaning |
|---|---|
| Stage | The stock as it is after one run, with that run's path; or the blank. |
| Pane | One part of the window: the 3D view, or a list or text beside it. |
