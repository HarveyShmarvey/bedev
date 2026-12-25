//! The 3D view's camera, named and saved views, layer toggles and hover
//! tooltip. All of it is how the window is looked at, never project state.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, opaque, row, scrollable, space, text, text_input};
use iced::{Center, Element, Fill, Font, Padding, Point, Size};

use crate::kit::STATUS;
use crate::outline;
use crate::palette::Palette;
use crate::part::PLACED;
use crate::scene::{Eye, Matrix};
use crate::viewport::{multiply, translation, turn};
use crate::words;
use crate::Message;

/// Radians from the top of the picture to the bottom.
pub const FOV: f32 = 0.7;

/// Radians the eye goes round for each pixel the mouse is dragged.
const DRAG: f32 = 0.008;

/// Farthest the eye may pan from the part's centre, in multiples of reach.
const MAX_PAN: f32 = 12.0;

/// How far from where the eye looks a tool's tip may be before the eye
/// follows it, as a share of how far is surely in view.
pub const KEPT: f32 = 0.9;

/// The seconds in which an eye following a tool goes most of the way to
/// it.
pub const FOLLOW: f32 = 0.35;

/// Farthest the eye may zoom out from the part's centre, in multiples of reach.
const MAX_BACK: f32 = 16.0;

/// How many saved custom views the window remembers.
pub const MAX_SAVED: usize = 24;

/// Default camera nudge increment, in degrees.
pub const DEFAULT_NUDGE: f32 = 15.0;

/// Largest allowed camera nudge increment, in degrees.
pub const MAX_NUDGE: f32 = 180.0;

/// Duration of an animated jump to a preset, normal, or saved view, in seconds.
pub const VIEW_GLIDE: f32 = 0.22;

/// The seconds an eye a hand has moved is left where it was put before it
/// follows a tool again.
pub const HELD: f32 = 0.6;

/// Duration of an animated camera nudge, in seconds.
pub const NUDGE_GLIDE: f32 = 0.12;

/// Width of the Views & Layers overlay card.
const CARD: f32 = 264.0;

/// Maximum height of the saved views list inside the overlay card.
const SAVED_HEIGHT: f32 = 136.0;

/// Where the eye is, about the part, in the stage's held frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aim {
    /// Radians round the frame's Z axis, from looking along +Y.
    pub around: f32,
    /// Radians above the frame's XY plane.
    pub above: f32,
    /// How far back the eye stands, as a share of the distance from which
    /// the whole part is in view.
    pub back: f32,
    /// Where the eye looks, offset from the part's centre in the held
    /// frame, as a share of the part's reach.
    pub pan: [f32; 3],
}

impl Default for Aim {
    fn default() -> Self {
        Self {
            around: -0.6,
            above: 0.6,
            back: 1.0,
            pan: [0.0; 3],
        }
    }
}

impl Aim {
    /// Camera right and up unit vectors in the held frame.
    pub fn axes(&self) -> ([f32; 3], [f32; 3]) {
        let (c, s) = (self.around.cos(), self.around.sin());
        let (ca, sa) = (self.above.cos(), self.above.sin());
        ([c, s, 0.0], [-sa * s, sa * c, ca])
    }

    /// The view looking straight down `normal` (the eye sitting on `+normal`),
    /// reset to the part's centre. Nothing when `normal` has no direction.
    pub fn along(normal: [f32; 3]) -> Option<Self> {
        let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        if !len.is_finite() || len < 1e-6 {
            return None;
        }
        let [nx, ny, nz] = normal.map(|c| c / len);
        let horiz = (nx * nx + ny * ny).sqrt();
        let (around, above) = if horiz <= 1e-5 {
            (0.0, if nz >= 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 })
        } else {
            (nx.atan2(-ny), nz.clamp(-1.0, 1.0).asin())
        };
        Some(Self {
            around,
            above,
            back: 1.0,
            pan: [0.0; 3],
        })
    }

    /// Half-angle the picture fits a unit sphere into, given aspect `wide`.
    fn half(wide: f32) -> f32 {
        let wide = if wide.is_finite() && wide > 0.0 {
            wide
        } else {
            1.0
        };
        (FOV / 2.0).min(((FOV / 2.0).tan() * wide).atan())
    }

    /// How far the eye stands from what it looks at in a picture of
    /// `size`, as a share of the part's reach.
    pub fn away(&self, size: Size) -> f32 {
        self.back / Self::half(size.width / size.height).sin()
    }

    /// The eye looking at `centre + pan * reach` (in the held frame) with the
    /// frame's Z axis up the picture, which is `wide` times as wide as it is
    /// high. `held` turns the part to the machine's frame.
    pub fn eye(&self, centre: [f32; 3], reach: f32, hold: f32, wide: f32, held: Matrix) -> Eye {
        let half = Self::half(wide);
        let whole = reach / half.sin();
        let away = whole * self.back;
        let pan_world = self.pan.map(|c| c * reach);
        let pan_dist = (pan_world[0] * pan_world[0]
            + pan_world[1] * pan_world[1]
            + pan_world[2] * pan_world[2])
            .sqrt();
        let hold = hold.max(reach) + pan_dist;
        let seen = [
            translation([0.0, 0.0, -away]),
            turn([1.0, 0.0, 0.0], self.above - FRAC_PI_2),
            turn([0.0, 0.0, 1.0], -self.around),
            translation(pan_world.map(|c| -c)),
            held,
            translation(centre.map(|c| -c)),
        ]
        .into_iter()
        .reduce(multiply)
        .unwrap_or(PLACED);
        Eye {
            seen,
            fov: FOV,
            near: (away - hold).max(away / 50.0),
            far: away + hold,
        }
    }

    /// The eye looking the same way from where the whole part is in view:
    /// at its centre, as far back as shows all of it.
    pub fn fitted(self) -> Self {
        Self {
            back: 1.0,
            pan: [0.0; 3],
            ..self
        }
    }

    /// The eye `waited` seconds on, following a tool whose tip is at
    /// `tip`: where it is from the part's centre in the held frame, as a
    /// share of the part's reach. While the tip is within [`KEPT`] of what
    /// is surely in view, a ball about where the eye looks, the eye stays;
    /// past that, where it looks goes after the tip, most of the way in
    /// [`FOLLOW`] seconds, without turning or coming nearer.
    pub fn following(mut self, tip: [f32; 3], waited: f32) -> Self {
        let off: [f32; 3] = std::array::from_fn(|a| tip[a] - self.pan[a]);
        let far = off.iter().map(|c| c * c).sum::<f32>().sqrt();
        let kept = KEPT * self.back;
        if !far.is_finite() || far <= kept {
            return self;
        }
        let share = (1.0 - (-waited.max(0.0) / FOLLOW).exp()) * (far - kept) / far;
        for (pan, off) in self.pan.iter_mut().zip(off) {
            *pan += off * share;
        }
        self.clamped()
    }

    /// Turns the eye about the look-at point for a mouse drag of `(dx, dy)` pixels.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.around -= dx * DRAG;
        self.above = (self.above + dy * DRAG).clamp(-FRAC_PI_2, FRAC_PI_2);
    }

    /// Pans the look-at point so the scene tracks the cursor 1:1 at the pivot
    /// depth, for a drag of `(dx, dy)` pixels inside a view of `size`.
    pub fn pan_by(&mut self, dx: f32, dy: f32, size: Size) {
        if size.height <= 0.0 || size.width <= 0.0 {
            return;
        }
        let half = Self::half(size.width / size.height);
        let scale = 2.0 * (self.back / half.sin()) * (FOV / 2.0).tan() / size.height;
        let (right, up) = self.axes();
        for a in 0..3 {
            self.pan[a] += (-right[a] * dx + up[a] * dy) * scale;
        }
        let len =
            (self.pan[0] * self.pan[0] + self.pan[1] * self.pan[1] + self.pan[2] * self.pan[2])
                .sqrt();
        if len > MAX_PAN {
            let keep = MAX_PAN / len;
            for c in &mut self.pan {
                *c *= keep;
            }
        }
    }

    /// Brings the eye nearer for `notches` of the wheel away from the user,
    /// and takes it back for notches toward them.
    pub fn wheel(&mut self, notches: f32) {
        self.back = (self.back * 0.9_f32.powf(notches)).clamp(0.05, MAX_BACK);
    }

    /// True when every component is finite and within valid bounds.
    pub fn valid(&self) -> bool {
        self.around.is_finite()
            && self.above.is_finite()
            && self.back.is_finite()
            && self.back > 0.0
            && self.pan.iter().all(|c| c.is_finite())
    }

    /// Clamps persisted values back into safe ranges.
    pub fn clamped(mut self) -> Self {
        self.above = self.above.clamp(-FRAC_PI_2, FRAC_PI_2);
        self.back = self.back.clamp(0.05, MAX_BACK);
        let len =
            (self.pan[0] * self.pan[0] + self.pan[1] * self.pan[1] + self.pan[2] * self.pan[2])
                .sqrt();
        if len > MAX_PAN {
            let keep = MAX_PAN / len;
            for c in &mut self.pan {
                *c *= keep;
            }
        }
        self
    }

    /// Returns this view orbited by one nudge increment of `degrees`.
    pub fn nudged(mut self, dir: Nudge, degrees: f32) -> Self {
        let step = degrees.to_radians();
        match dir {
            Nudge::Left => self.around += step,
            Nudge::Right => self.around -= step,
            Nudge::Up => self.above = (self.above + step).clamp(-FRAC_PI_2, FRAC_PI_2),
            Nudge::Down => self.above = (self.above - step).clamp(-FRAC_PI_2, FRAC_PI_2),
        }
        self
    }

    /// Interpolates between two views at `t` in `[0, 1]`, taking the shortest
    /// angular path round Z.
    pub fn lerp(from: Self, to: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let delta_around = (to.around - from.around + PI).rem_euclid(TAU) - PI;
        Self {
            around: from.around + delta_around * t,
            above: from.above + (to.above - from.above) * t,
            back: from.back + (to.back - from.back) * t,
            pan: std::array::from_fn(|a| from.pan[a] + (to.pan[a] - from.pan[a]) * t),
        }
    }
}

/// Direction of an incremental camera orbit nudge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nudge {
    Left,
    Up,
    Down,
    Right,
}

impl Nudge {
    pub const ALL: [Nudge; 4] = [Nudge::Left, Nudge::Up, Nudge::Down, Nudge::Right];

    pub fn symbol(self) -> &'static str {
        match self {
            Nudge::Left => "\u{2190}",
            Nudge::Up => "\u{2191}",
            Nudge::Down => "\u{2193}",
            Nudge::Right => "\u{2192}",
        }
    }
}

/// Smooth ease-out transition between two camera views.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide {
    pub from: Aim,
    pub to: Aim,
    pub elapsed: f32,
    pub duration: f32,
}

impl Glide {
    pub fn to(from: Aim, to: Aim, duration: f32) -> Self {
        Self {
            from,
            to,
            elapsed: 0.0,
            duration: duration.max(1e-4),
        }
    }

    /// Advances the transition by `dt` seconds. Returns the interpolated aim
    /// and `true` once it has arrived at `to`.
    pub fn step(&mut self, dt: f32) -> (Aim, bool) {
        self.elapsed += dt.max(0.0);
        if self.elapsed >= self.duration {
            return (self.to, true);
        }
        let u = (self.elapsed / self.duration).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - u).powi(3);
        (Aim::lerp(self.from, self.to, eased), false)
    }
}

/// Parses a camera nudge increment in degrees: finite and in `(0, 180]`.
pub fn parse_nudge(typed: &str) -> Option<f32> {
    let deg: f32 = typed.trim().parse().ok()?;
    (deg.is_finite() && deg > 0.0 && deg <= MAX_NUDGE).then_some(deg)
}

/// Formats a camera nudge increment concisely without unnecessary decimals.
pub fn format_nudge(deg: f32) -> String {
    let rounded = (deg * 100.0).round() / 100.0;
    if (rounded - rounded.round()).abs() < 1e-4 {
        format!("{}", rounded.round() as i32)
    } else {
        let s = format!("{rounded:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Standard orthographic-style camera directions in the held frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Iso,
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
}

impl Preset {
    pub const TOP_ROW: [Preset; 4] = [Preset::Iso, Preset::Top, Preset::Bottom, Preset::Front];
    pub const BOTTOM_ROW: [Preset; 3] = [Preset::Back, Preset::Left, Preset::Right];

    pub fn word(self) -> &'static str {
        match self {
            Preset::Iso => words::views::ISO,
            Preset::Top => words::views::TOP,
            Preset::Bottom => words::views::BOTTOM,
            Preset::Front => words::views::FRONT,
            Preset::Back => words::views::BACK,
            Preset::Left => words::views::LEFT,
            Preset::Right => words::views::RIGHT,
        }
    }

    pub fn aim(self) -> Aim {
        match self {
            Preset::Iso => Aim::default(),
            Preset::Top => Aim {
                around: 0.0,
                above: FRAC_PI_2,
                back: 1.0,
                pan: [0.0; 3],
            },
            Preset::Bottom => Aim {
                around: 0.0,
                above: -FRAC_PI_2,
                back: 1.0,
                pan: [0.0; 3],
            },
            Preset::Front => Aim {
                around: 0.0,
                above: 0.0,
                back: 1.0,
                pan: [0.0; 3],
            },
            Preset::Back => Aim {
                around: PI,
                above: 0.0,
                back: 1.0,
                pan: [0.0; 3],
            },
            Preset::Left => Aim {
                around: -FRAC_PI_2,
                above: 0.0,
                back: 1.0,
                pan: [0.0; 3],
            },
            Preset::Right => Aim {
                around: FRAC_PI_2,
                above: 0.0,
                back: 1.0,
                pan: [0.0; 3],
            },
        }
    }
}

/// Which parts of the 3D scene are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Stock,
    /// The finished part.
    Finished,
    Path,
    Tool,
    Drawing,
    /// What holds the part in the setup that is shown.
    Fixtures,
    /// Optional reference grid lying under the stock on the XY plane.
    Grid,
}

/// What the part in the 3D view is coloured by: one of these at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Seen {
    /// Nothing: the stock and the drawing in their own colours.
    #[default]
    Plain,
    /// How far each surface and hole is done: the part as the list of
    /// what is still to do.
    ToDo,
    /// How far the stock stands off the finished part.
    Leftover,
}

impl Seen {
    pub const ALL: [Seen; 3] = [Seen::Plain, Seen::ToDo, Seen::Leftover];

    pub fn word(self) -> &'static str {
        match self {
            Seen::Plain => words::views::PLAIN,
            Seen::ToDo => words::todo::WORD,
            Seen::Leftover => words::leftover::WORD,
        }
    }
}

impl Layer {
    pub const ALL: [Layer; 7] = [
        Layer::Stock,
        Layer::Finished,
        Layer::Path,
        Layer::Tool,
        Layer::Drawing,
        Layer::Fixtures,
        Layer::Grid,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Layer::Stock => words::views::STOCK,
            Layer::Finished => words::views::FINISHED,
            Layer::Path => words::views::PATH,
            Layer::Tool => words::views::TOOL,
            Layer::Drawing => words::views::DRAWING,
            Layer::Fixtures => words::views::FIXTURES,
            Layer::Grid => words::views::GRID,
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Layer::Stock => words::views::SHOW_OR_HIDE_THE_CUT_STOCK,
            Layer::Finished => words::views::SHOW_OR_HIDE_THE_FINISHED_PART,
            Layer::Path => words::views::SHOW_OR_HIDE_THE_TOOLPATH,
            Layer::Tool => words::views::SHOW_OR_HIDE_THE_CUTTING_TOOL,
            Layer::Drawing => words::views::SHOW_OR_HIDE_SURFACES_CURVES_AND,
            Layer::Fixtures => words::views::SHOW_OR_HIDE_FIXTURES_HOLDING_THE,
            Layer::Grid => words::views::SHOW_OR_HIDE_THE_XY_REFERENCE,
        }
    }
}

/// Visibility switches for the 3D view's layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layers {
    pub stock: bool,
    /// Whether the finished part is shown, once it has been switched.
    /// Until then it is shown on a project with no runs and on no other.
    pub finished: Option<bool>,
    pub path: bool,
    pub tool: bool,
    pub drawing: bool,
    /// Whether what holds the part is shown. It is not remembered: a
    /// window opens with the fixtures shown.
    pub fixtures: bool,
    /// Whether the XY reference grid is shown under the stock.
    pub grid: bool,
    /// What the part is coloured by. It is not remembered: a window
    /// opens with the part plain.
    pub seen: Seen,
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            stock: true,
            finished: None,
            path: true,
            tool: true,
            drawing: true,
            fixtures: true,
            grid: false,
            seen: Seen::Plain,
        }
    }
}

impl Layers {
    /// The layers as they are shown on a project that has runs, or none:
    /// each switched one way or the other.
    pub fn of(self, runs: bool) -> Layers {
        Layers {
            finished: Some(self.finished.unwrap_or(!runs)),
            ..self
        }
    }

    /// Whether a layer is shown. The finished part is shown only once it
    /// is switched on: see [`Layers::of`].
    pub fn get(self, layer: Layer) -> bool {
        match layer {
            Layer::Stock => self.stock,
            Layer::Finished => self.finished == Some(true),
            Layer::Path => self.path,
            Layer::Tool => self.tool,
            Layer::Drawing => self.drawing,
            Layer::Fixtures => self.fixtures,
            Layer::Grid => self.grid,
        }
    }

    pub fn set(&mut self, layer: Layer, on: bool) {
        match layer {
            Layer::Stock => self.stock = on,
            Layer::Finished => self.finished = Some(on),
            Layer::Path => self.path = on,
            Layer::Tool => self.tool = on,
            Layer::Drawing => self.drawing = on,
            Layer::Fixtures => self.fixtures = on,
            Layer::Grid => self.grid = on,
        }
    }

    /// Switches a layer the other way from how it is shown on a project
    /// that has runs, or none.
    pub fn toggle(&mut self, layer: Layer, runs: bool) {
        self.set(layer, !self.of(runs).get(layer));
    }
}

/// A camera view named and saved by the user.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub name: String,
    pub aim: Aim,
}

/// What the cursor is hovering over in the 3D view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hover {
    /// Which item of `Part::drawing.items`.
    pub item: usize,
    /// Cursor position relative to the 3D view's top-left corner.
    pub at: Point,
    /// Size of the 3D view, so the tooltip stays within it.
    pub size: Size,
}

/// Messages from the 3D view's camera, Views & Layers overlay and hover.
#[derive(Debug, Clone)]
pub enum Act {
    /// Show or hide the Views & Layers overlay.
    Panel(bool),
    /// Snap the eye to a named preset.
    Preset(Preset),
    /// Look straight down the chosen statement's tool/surface axis.
    Normal,
    /// Stand back, looking the same way, to where the whole part is in
    /// view.
    Fit,
    /// Orbit the camera by one nudge increment.
    Nudge(Nudge),
    /// Nudge increment typed in degrees.
    NudgeTyped(String),
    /// Camera moved by dragging or scrolling in the 3D view.
    Moved(Aim),
    /// Toggle a layer on or off.
    Layer(Layer),
    /// Colour the part by this, in the place of what it was coloured by.
    Seen(Seen),
    /// Name typed for a custom view to save.
    Typed(String),
    /// Save the current camera pose as a named view.
    Save,
    /// Jump to a saved custom view by index.
    Apply(usize),
    /// Delete a saved custom view by index.
    Remove(usize),
    /// The 3D view is this large now.
    Sized(Size),
    /// Cursor moved onto, across, or off a drawing item in 3D.
    Hover(Option<Hover>),
}

/// Sanitizes a saved view name to one clean single line, or gives it a
/// numbered fallback when empty.
pub fn clean_name(typed: &str, existing: &[Saved]) -> String {
    let cleaned: String = typed
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = cleaned.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    let mut n = existing.len() + 1;
    loop {
        let candidate = words::views::view_numbered(&n);
        if !existing.iter().any(|s| s.name == candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// A compact heading inside the Views & Layers card.
fn heading<'a>(word: &'a str, palette: Palette) -> Element<'a, Message> {
    text(word.to_uppercase())
        .size(STATUS)
        .color(palette.quiet)
        .wrapping(Wrapping::None)
        .into()
}

/// The floating translucent Views & Layers card anchored to the top-right
/// of the 3D view. Wrapped in [`opaque`] so clicks and scrolls inside the
/// card never pass through to the 3D camera underneath.
pub fn overlay<'a>(
    layers: Layers,
    saved: &'a [Saved],
    draft: &'a str,
    nudge: f32,
    nudge_draft: Option<&'a str>,
    has_normal: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let preset_btn = |preset: Preset| {
        button(
            text(preset.word())
                .size(STATUS)
                .width(Fill)
                .align_x(Center)
                .wrapping(Wrapping::None),
        )
        .on_press(Message::View(Act::Preset(preset)))
        .padding([3, 4])
        .width(Fill)
        .style(move |_, status| palette.small(true, status))
    };

    let mut top_row = row![].spacing(4);
    for preset in Preset::TOP_ROW {
        top_row = top_row.push(preset_btn(preset));
    }

    let mut bottom_row = row![].spacing(4);
    for preset in Preset::BOTTOM_ROW {
        bottom_row = bottom_row.push(preset_btn(preset));
    }
    let normal_btn = button(
        text(words::views::NORMAL)
            .size(STATUS)
            .width(Fill)
            .align_x(Center)
            .wrapping(Wrapping::None),
    )
    .on_press_maybe(has_normal.then_some(Message::View(Act::Normal)))
    .padding([3, 4])
    .width(Fill)
    .style(move |_, status| palette.small(has_normal, status));
    bottom_row = bottom_row.push(normal_btn);

    let mut nudge_row = row![].spacing(4).align_y(Center);
    for dir in Nudge::ALL {
        nudge_row = nudge_row.push(
            button(
                text(dir.symbol())
                    .size(STATUS)
                    .width(Fill)
                    .align_x(Center)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::View(Act::Nudge(dir)))
            .padding([3, 4])
            .width(Fill)
            .style(move |_, status| palette.small(true, status)),
        );
    }
    let nudge_text = nudge_draft
        .map(str::to_string)
        .unwrap_or_else(|| format_nudge(nudge));
    let nudge_wrong = nudge_draft.is_some_and(|typed| parse_nudge(typed).is_none());
    let nudge_input = text_input(words::views::NUDGE_HINT, &nudge_text)
        .on_input(|typed| Message::View(Act::NudgeTyped(typed)))
        .font(Font::MONOSPACE)
        .size(STATUS)
        .padding([3, 5])
        .width(44)
        .style(move |_, status| palette.input(nudge_wrong, status));
    nudge_row = nudge_row.push(nudge_input).push(
        text(words::views::DEGREES)
            .size(STATUS)
            .color(palette.quiet),
    );

    let mut layer_row = row![].spacing(4);
    for layer in Layer::ALL {
        let on = layers.get(layer);
        let toggle = button(
            text(layer.word())
                .size(STATUS)
                .align_x(Center)
                .wrapping(Wrapping::None),
        )
        .on_press(Message::View(Act::Layer(layer)))
        .padding([3, 6])
        .style(move |_, status| palette.switch(on, status));
        layer_row = layer_row.push(crate::hint::hinted(
            toggle,
            layer.hint(),
            crate::hint::Side::Over,
            palette,
        ));
    }
    let layer_row = layer_row.wrap().vertical_spacing(4);

    let mut saved_rows = column![].spacing(3);
    if saved.is_empty() {
        saved_rows = saved_rows.push(
            text(words::views::NONE_SAVED)
                .size(STATUS)
                .color(palette.quiet)
                .wrapping(Wrapping::None),
        );
    } else {
        for (at, view) in saved.iter().enumerate() {
            let pick = button(text(&view.name).size(STATUS).wrapping(Wrapping::None))
                .on_press(Message::View(Act::Apply(at)))
                .padding([3, 6])
                .width(Fill)
                .clip(true)
                .style(move |_, status| palette.row(false, status));
            let del = button(
                text(words::views::TAKE)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::View(Act::Remove(at)))
            .padding([3, 6])
            .style(move |_, status| palette.small(true, status));
            saved_rows = saved_rows.push(row![pick, del].spacing(3).align_y(Center));
        }
    }
    let saved_list = scrollable(saved_rows)
        .direction(scrollable::Direction::Vertical(outline::bar()))
        .style(move |_, status| palette.scroll(status))
        .height(iced::Length::Shrink);
    let saved_box = container(saved_list).max_height(SAVED_HEIGHT);

    let name_input = text_input(words::views::NAME_VIEW, draft)
        .on_input(|typed| Message::View(Act::Typed(typed)))
        .on_submit(Message::View(Act::Save))
        .size(STATUS)
        .padding([3, 6])
        .width(Fill)
        .style(move |_, status| palette.input(false, status));
    let save_btn = button(
        text(words::views::SAVE)
            .size(STATUS)
            .wrapping(Wrapping::None),
    )
    .on_press(Message::View(Act::Save))
    .padding([3, 8])
    .style(move |_, status| palette.small(true, status));

    let hint = text(words::views::DRAG_ORBIT_RIGHT_MIDDLE_SHIFT_PAN)
        .size(STATUS)
        .color(palette.quiet)
        .wrapping(Wrapping::None);

    let card = container(
        column![
            heading(words::views::VIEW, palette),
            top_row,
            bottom_row,
            space::vertical().height(4),
            heading(words::views::NUDGE, palette),
            nudge_row,
            space::vertical().height(4),
            heading(words::views::LAYERS, palette),
            layer_row,
            space::vertical().height(4),
            heading(words::views::SAVED_VIEWS, palette),
            saved_box,
            row![name_input, save_btn].spacing(4).align_y(Center),
            hint,
        ]
        .spacing(5),
    )
    .width(CARD)
    .padding(10)
    .style(move |_| palette.overlay());

    container(opaque(card))
        .width(Fill)
        .align_x(iced::Right)
        .padding(Padding {
            top: 8.0,
            right: 8.0,
            bottom: 0.0,
            left: 0.0,
        })
        .into()
}

/// Non-interactive floating tooltip positioned near the cursor when hovering
/// a drawing item in the 3D view.
pub fn tooltip<'a>(label: String, hover: Hover, palette: Palette) -> Element<'a, Message> {
    // Place slightly below-right of the cursor, clamped inside the view so
    // it never clips past the right or bottom edges: it is taken to be as
    // wide as its longest line's letters, and as high as its lines.
    let lines = label.lines().count().max(1) as f32;
    let longest = label.lines().map(|line| line.chars().count()).max();
    let wide = (longest.unwrap_or(0) as f32 * STATUS * 0.6 + 16.0).max(160.0);
    let pill = container(
        text(label)
            .size(STATUS)
            .color(palette.text)
            .wrapping(Wrapping::None),
    )
    .padding([3, 8])
    .style(move |_| palette.tooltip());
    let approx_w = (hover.at.x + 14.0)
        .min((hover.size.width - wide).max(6.0))
        .max(6.0);
    let approx_h = (hover.at.y + 16.0)
        .min((hover.size.height - 16.0 - 16.0 * lines).max(6.0))
        .max(6.0);

    container(pill)
        .padding(Padding {
            top: approx_h,
            left: approx_w,
            right: 0.0,
            bottom: 0.0,
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::viewport::perspective;

    #[test]
    fn the_finished_part_is_shown_on_a_project_with_no_runs_until_it_is_switched() {
        let first = Layers::default();
        assert!(first.of(false).get(Layer::Finished));
        assert!(!first.of(true).get(Layer::Finished));
        // Switched where it is shown, it is hidden on every project.
        let mut off = first;
        off.toggle(Layer::Finished, false);
        assert_eq!(off.finished, Some(false));
        assert!(!off.of(false).get(Layer::Finished) && !off.of(true).get(Layer::Finished));
        // Switched where it is not, it is shown on every project.
        let mut on = first;
        on.toggle(Layer::Finished, true);
        assert!(on.of(false).get(Layer::Finished) && on.of(true).get(Layer::Finished));
        // The other layers are what they are whatever the runs.
        let mut stock = first;
        stock.toggle(Layer::Stock, true);
        assert!(!stock.stock && stock.finished.is_none());
    }

    fn apply(m: Matrix, p: [f32; 4]) -> [f32; 4] {
        std::array::from_fn(|row| (0..4).map(|k| m[k][row] * p[k]).sum())
    }

    fn project(eye: &Eye, p: [f32; 3], size: Size) -> [f32; 2] {
        let proj = perspective(eye.fov, size.width / size.height, eye.near, eye.far);
        let clip = apply(multiply(proj, eye.seen), [p[0], p[1], p[2], 1.0]);
        let ndc_x = clip[0] / clip[3];
        let ndc_y = clip[1] / clip[3];
        [
            (ndc_x + 1.0) * 0.5 * size.width,
            (1.0 - ndc_y) * 0.5 * size.height,
        ]
    }

    #[test]
    fn panning_tracks_the_cursor_one_to_one_at_the_pivot_plane() {
        let size = Size::new(800.0, 600.0);
        let centre = [30.0, -10.0, 5.0];
        let reach = 40.0;
        for mut aim in [
            Aim::default(),
            Preset::Top.aim(),
            Preset::Front.aim(),
            Preset::Right.aim(),
        ] {
            let before = project(
                &aim.eye(centre, reach, reach, size.width / size.height, PLACED),
                centre,
                size,
            );
            let (dx, dy) = (45.0, -30.0);
            aim.pan_by(dx, dy, size);
            let after = project(
                &aim.eye(centre, reach, reach, size.width / size.height, PLACED),
                centre,
                size,
            );
            assert!(
                (after[0] - before[0] - dx).abs() < 0.25,
                "{aim:?} x: before={before:?} after={after:?}"
            );
            assert!(
                (after[1] - before[1] - dy).abs() < 0.25,
                "{aim:?} y: before={before:?} after={after:?}"
            );
        }
    }

    #[test]
    fn aim_along_looks_straight_down_any_normal() {
        let normals = [
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [0.0, -1.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, -0.5, 0.8660254],
            [0.4, 0.5, 0.7681146],
        ];
        for n in normals {
            let aim = Aim::along(n).expect("unit normal has an aim");
            let eye = aim.eye([0.0; 3], 10.0, 10.0, 1.0, PLACED);
            let tip = apply(eye.seen, [n[0], n[1], n[2], 1.0]);
            let origin = apply(eye.seen, [0.0, 0.0, 0.0, 1.0]);
            // Looking down -normal means +normal points straight toward the eye (+Z in eye space).
            let dir = [tip[0] - origin[0], tip[1] - origin[1], tip[2] - origin[2]];
            assert!(
                dir[0].abs() < 1e-4 && dir[1].abs() < 1e-4 && (dir[2] - 1.0).abs() < 1e-4,
                "n={n:?} -> dir={dir:?}"
            );
        }
        assert!(Aim::along([0.0, 0.0, 0.0]).is_none());
    }

    #[test]
    fn presets_face_the_expected_cardinal_directions() {
        let cases = [
            (Preset::Top, [0.0, 0.0, 1.0]),
            (Preset::Bottom, [0.0, 0.0, -1.0]),
            (Preset::Front, [0.0, -1.0, 0.0]),
            (Preset::Back, [0.0, 1.0, 0.0]),
            (Preset::Right, [1.0, 0.0, 0.0]),
            (Preset::Left, [-1.0, 0.0, 0.0]),
        ];
        for (preset, toward_eye) in cases {
            let eye = preset.aim().eye([0.0; 3], 10.0, 10.0, 1.0, PLACED);
            let a = apply(eye.seen, [0.0, 0.0, 0.0, 1.0]);
            let b = apply(eye.seen, [toward_eye[0], toward_eye[1], toward_eye[2], 1.0]);
            let dir = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            assert!(
                dir[0].abs() < 1e-4 && dir[1].abs() < 1e-4 && (dir[2] - 1.0).abs() < 1e-4,
                "{preset:?} -> {dir:?}"
            );
        }
    }

    #[test]
    fn clean_name_trims_and_picks_next_free_number_when_blank() {
        let existing = vec![
            Saved {
                name: "view 1".to_string(),
                aim: Aim::default(),
            },
            Saved {
                name: "view 2".to_string(),
                aim: Aim::default(),
            },
        ];
        assert_eq!(clean_name("  Bevel\ncloseup  ", &existing), "Bevel closeup");
        assert_eq!(clean_name("   ", &existing), "view 3");
    }

    #[test]
    fn aim_lerp_takes_the_shortest_angle_across_pi() {
        let from = Aim {
            around: PI - 0.1,
            above: 0.0,
            back: 1.0,
            pan: [0.0; 3],
        };
        let to = Aim {
            around: -PI + 0.1,
            above: 0.4,
            back: 2.0,
            pan: [1.0, -1.0, 0.0],
        };
        let mid = Aim::lerp(from, to, 0.5);
        // Halfway between +(PI - 0.1) and -(PI - 0.1) is PI (0.1 rad step), not 0.
        assert!((mid.around - PI).abs() < 1e-4, "{mid:?}");
        assert!((mid.above - 0.2).abs() < 1e-4);
        assert!((mid.back - 1.5).abs() < 1e-4);
        assert!((mid.pan[0] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn glide_eases_out_and_finishes_on_target() {
        let from = Aim::default();
        let to = Preset::Top.aim();
        let mut glide = Glide::to(from, to, 0.2);
        let (early, done) = glide.step(0.05);
        assert!(!done);
        // Cubic ease-out moves more than half the distance in the first quarter.
        assert!(early.above > (from.above + to.above) * 0.5);
        let (end, done) = glide.step(0.5);
        assert!(done);
        assert_eq!(end, to);
    }

    #[test]
    fn nudge_orbits_by_degrees_and_clamps_elevation() {
        let base = Aim {
            around: 0.0,
            above: 0.0,
            back: 1.0,
            pan: [0.0; 3],
        };
        let left = base.nudged(Nudge::Left, 15.0);
        assert!((left.around - 15.0_f32.to_radians()).abs() < 1e-5);
        let right = left.nudged(Nudge::Right, 15.0);
        assert!(right.around.abs() < 1e-5);
        let high = base.nudged(Nudge::Up, 120.0);
        assert_eq!(high.above, FRAC_PI_2);
        let low = base.nudged(Nudge::Down, 120.0);
        assert_eq!(low.above, -FRAC_PI_2);
        assert_eq!(parse_nudge("15"), Some(15.0));
        assert_eq!(parse_nudge("2.5"), Some(2.5));
        assert_eq!(parse_nudge("0"), None);
        assert_eq!(parse_nudge("-5"), None);
        assert_eq!(parse_nudge("200"), None);
        assert_eq!(format_nudge(15.0), "15");
        assert_eq!(format_nudge(2.5), "2.5");
    }
}
