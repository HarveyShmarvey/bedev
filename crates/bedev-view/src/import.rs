//! How a STEP file that was picked is to be imported: how far the blank
//! stands past the model, which way is up and which solid is the part, in
//! the words `cargo bedev import` takes and with its defaults. It stands
//! over the strip at the window's foot until the project is opened, so
//! what was refused is typed over where it was typed. Meanwhile the 3D
//! view shows the solid as it would be imported, inside its blank, and
//! each change to what is said changes it at once; a flat face of it
//! pressed is offered to be the one that faces up.

use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use bedev_import::{
    Allowance, Asking, Bounds, ImportError, OptionError, Options, PreviewFace, Up, UpError,
};
use iced::advanced::widget::operation::focusable::focus;
use iced::advanced::widget::{Id, Operation};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, opaque, row, shader, stack, text, text_input};
use iced::{Bottom, Center, Element, Fill, Font, Left};

use crate::file::{FileError, Want};
use crate::palette::Palette;
use crate::preview::{self, Looked, Previewing};
use crate::scene::{Shape, Shapes};
use crate::{Message, Window, STATUS};

/// What is typed of an import.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Allowance,
    Solid,
}

impl Field {
    /// The name it goes by among the widgets.
    fn id(self) -> Id {
        Id::new(match self {
            Field::Allowance => "import allowance",
            Field::Solid => "import solid",
        })
    }
}

/// Why a model is not imported as it was asked to be.
#[derive(Debug, Clone)]
pub enum Refused {
    /// What is typed does not say what it is typed for.
    Typed(OptionError),
    /// The import was tried and failed.
    Import(Arc<FileError>),
}

impl Refused {
    /// Where what was refused is typed, when that is known.
    fn field(&self) -> Option<Field> {
        match self {
            Refused::Typed(e) => match e.asking() {
                Asking::Allowance => Some(Field::Allowance),
                Asking::Solid => Some(Field::Solid),
                Asking::Up => None,
            },
            Refused::Import(e) => match &**e {
                FileError::Import(_, ImportError::Solid { .. }) => Some(Field::Solid),
                _ => None,
            },
        }
    }
}

/// What is said of a solid the sidecar refused, in the words of the
/// strip: the file `step` holds `solids` solids, and `asked` is the one
/// that was asked for, if one was.
fn solid_refused(step: &std::path::Path, asked: Option<u32>, solids: u32) -> String {
    let name = step.file_name().unwrap_or(step.as_os_str());
    let name = name.to_string_lossy();
    match (asked, solids) {
        (_, 0) => format!("{name} holds no solid to be the part"),
        (Some(asked), 1) => {
            format!("{name} holds no solid {asked}: it holds one, so leave solid empty")
        }
        (Some(asked), _) => format!(
            "{name} holds no solid {asked}: say in solid which is the part, from 1 to {solids}"
        ),
        (None, _) => format!(
            "{name} holds {solids} solids: say in solid which is the part, from 1 to {solids}"
        ),
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Typed(e) => write!(f, "{e}"),
            Refused::Import(e) => match &**e {
                FileError::Import(step, ImportError::Solid { asked, solids, .. }) => {
                    f.write_str(&solid_refused(step, *asked, *solids))
                }
                e => write!(f, "{e}"),
            },
        }
    }
}

impl std::error::Error for Refused {}

/// A STEP file that was picked, and how it is to be imported as far as
/// that is said.
#[derive(Debug, Clone)]
pub struct Importing {
    step: PathBuf,
    allowance: String,
    up: Up,
    solid: String,
    /// Why it was not imported, if it was tried as it is said, or why it
    /// could not be looked at.
    refused: Option<Refused>,
    /// What is to be given the keyboard at the next frame.
    give: Option<Field>,
    /// What is shown of the file, once a look at it has come.
    looked: Option<Arc<Looked>>,
    /// The look at the file last asked for, until it comes.
    awaited: Option<u64>,
    /// A look at the file to be asked for at the next frame.
    asked: Option<Look>,
    /// How far the blank stands past the model as last typed so that it
    /// reads.
    grown: Allowance,
    /// The face of the model last pressed, by its place among the faces.
    face: Option<usize>,
    /// The blank as the model is turned, in the setup's frame.
    blank: Option<Bounds>,
    /// What the view draws: the model, the blank, and the face pressed.
    shapes: Option<Arc<Shapes>>,
    /// The face pressed as a shape, kept while it is the one pressed.
    lit: Option<Arc<Shape>>,
}

/// A look at one solid of a STEP file, asked for off the thread that
/// draws.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// What tells this look from those asked for before it.
    pub serial: u64,
    pub step: PathBuf,
    pub solid: Option<u32>,
}

/// The serial of the next look asked for, of any file.
static LOOKS: AtomicU64 = AtomicU64::new(1);

/// What is done to an import that is being asked for.
#[derive(Debug, Clone)]
pub enum Act {
    /// What is typed here is now this.
    Typed(Field, String),
    /// This axis of the model is up.
    Up(Up),
    /// This triangle of the model shown was pressed, or nothing of it.
    Pressed(Option<usize>),
    /// The face pressed is the one that faces up.
    FaceUp,
    /// Import it.
    Begin,
    /// Import nothing.
    Abandon,
}

impl Importing {
    /// A file to be imported as the command does when it is told nothing
    /// more, and looked at at once.
    pub fn of(step: PathBuf) -> Self {
        let mut importing = Self {
            step,
            allowance: String::new(),
            up: Up::default(),
            solid: String::new(),
            refused: None,
            give: Some(Field::Allowance),
            looked: None,
            awaited: None,
            asked: None,
            grown: Allowance::default(),
            face: None,
            blank: None,
            shapes: None,
            lit: None,
        };
        importing.look(None);
        importing
    }

    /// Asks for a look at a solid of the file, in the place of any asked
    /// for before.
    fn look(&mut self, solid: Option<u32>) {
        let serial = LOOKS.fetch_add(1, Ordering::Relaxed);
        self.awaited = Some(serial);
        self.asked = Some(Look {
            serial,
            step: self.step.clone(),
            solid,
        });
    }

    /// The look at the file to be asked for, once.
    pub fn take_look(&mut self) -> Option<Look> {
        self.asked.take()
    }

    /// Takes in a look at the file that came, or why it did not. Only
    /// the last asked for is taken. A file of several solids that was
    /// asked for none says so, and its first is shown.
    pub fn came(&mut self, serial: u64, looked: Result<Arc<Looked>, Arc<FileError>>) {
        if self.awaited != Some(serial) {
            return;
        }
        self.awaited = None;
        match looked {
            Ok(looked) => {
                self.looked = Some(looked);
                self.face = None;
                self.lit = None;
                self.draw();
            }
            Err(why) => {
                let several = matches!(
                    &*why,
                    FileError::Import(_, ImportError::Solid { asked: None, solids, .. })
                        if *solids > 1
                );
                self.refuse(Refused::Import(why));
                if several {
                    self.look(Some(1));
                }
            }
        }
    }

    /// Makes again what the view draws, as the model is turned and its
    /// blank grown now.
    fn draw(&mut self) {
        let Some(looked) = &self.looked else {
            (self.blank, self.shapes) = (None, None);
            return;
        };
        let blank = looked.bare.turned(self.up).bounds.with(&self.grown);
        let mut shapes = vec![looked.model.clone(), Arc::new(preview::blank(&blank))];
        shapes.extend(self.lit.clone());
        self.blank = Some(blank);
        self.shapes = Some(Arc::new(Shapes(shapes)));
    }

    /// The face pressed, and the axis that is up when it faces up, or why
    /// none is.
    fn offered(&self) -> Option<(&PreviewFace, Result<Up, UpError>)> {
        let face = self.looked.as_ref()?.bare.faces.get(self.face?)?;
        Some((face, face.up()))
    }

    /// Shows the solid that is said, when it reads and another is shown.
    fn solid_said(&mut self) {
        let typed = self.solid.trim();
        let solid = if typed.is_empty() {
            None
        } else {
            let mut options = Options::default();
            if options.read(Asking::Solid, typed).is_err() {
                return;
            }
            options.setup.solid
        };
        // With none said, the first of several is shown.
        let shown = self.looked.as_ref().map(|looked| looked.bare.solid);
        if shown.is_none() || shown != Some(solid.unwrap_or(1)) {
            self.look(solid.or(shown.map(|_| 1)));
        } else {
            self.awaited = None;
            self.asked = None;
        }
    }

    /// Grows the blank by the allowance that is said, when it reads.
    fn allowance_said(&mut self) {
        let typed = self.allowance.trim();
        if typed.is_empty() {
            self.grown = Allowance::default();
        } else {
            let mut options = Options::default();
            if options.read(Asking::Allowance, typed).is_err() {
                return;
            }
            self.grown = options.allowance;
        }
        self.draw();
    }

    /// Takes in why it was not imported. The keyboard goes to what is to
    /// be typed over.
    pub fn refuse(&mut self, why: Refused) {
        self.give = why.field();
        self.refused = Some(why);
    }

    /// The operation that gives the keyboard to what is to have it, once.
    pub fn give(&mut self) -> Option<Box<dyn Operation>> {
        let field = self.give.take()?;
        Some(Box::new(focus(field.id())))
    }

    /// What the window asks for to have it imported. What is left empty
    /// is not said, as an option left off the command is not.
    fn want(&self) -> Result<Want, Refused> {
        let mut options = Options::default();
        options.setup.up = self.up;
        let typed = [
            (Asking::Allowance, &self.allowance),
            (Asking::Solid, &self.solid),
        ];
        for (asking, typed) in typed {
            let typed = typed.trim();
            if !typed.is_empty() {
                options.read(asking, typed).map_err(Refused::Typed)?;
            }
        }
        Ok(Want::Import {
            step: self.step.clone(),
            setup: options.setup,
            allowance: options.allowance,
        })
    }
}

impl Window {
    /// Does something to the import that is being asked for. Nothing is
    /// done to one that has begun.
    pub(crate) fn import(&mut self, act: Act) {
        if self.filing.is_some() {
            return;
        }
        let Some(importing) = &mut self.importing else {
            return;
        };
        match act {
            Act::Typed(field, typed) => {
                importing.refused = None;
                match field {
                    Field::Allowance => {
                        importing.allowance = typed;
                        importing.allowance_said();
                    }
                    Field::Solid => {
                        importing.solid = typed;
                        importing.solid_said();
                    }
                }
            }
            Act::Up(up) => {
                importing.up = up;
                importing.refused = None;
                importing.draw();
            }
            Act::Pressed(triangle) => {
                let looked = importing.looked.as_ref();
                let face = looked.zip(triangle).and_then(|(looked, triangle)| {
                    let face = looked.bare.face_of(triangle)?;
                    let at = looked
                        .bare
                        .faces
                        .iter()
                        .position(|f| std::ptr::eq(f, face))?;
                    Some((at, preview::lit(&looked.model, face.triangles.clone())))
                });
                importing.face = face.as_ref().map(|(at, _)| *at);
                importing.lit = face.map(|(_, lit)| Arc::new(lit));
                importing.draw();
            }
            Act::FaceUp => {
                if let Some((_, Ok(up))) = importing.offered() {
                    importing.up = up;
                    importing.refused = None;
                    importing.draw();
                }
            }
            Act::Begin => match importing.want() {
                Ok(want) => {
                    importing.refused = None;
                    self.update(Message::File(want));
                }
                Err(why) => importing.refuse(why),
            },
            Act::Abandon => self.end_import(),
        }
    }

    /// Drops the import being asked for. The 3D view shows the project
    /// again from where the window's eye is.
    pub(crate) fn end_import(&mut self) {
        if self.importing.take().is_some() {
            self.aim_epoch = self.aim_epoch.wrapping_add(1);
        }
    }

    /// The look at a STEP file to be asked for, once.
    pub(crate) fn take_look(&mut self) -> Option<Look> {
        self.importing.as_mut()?.take_look()
    }

    /// Takes in a look at a STEP file being imported, or why there is
    /// none. One at a file no longer being imported is nothing.
    pub(crate) fn looked(&mut self, serial: u64, looked: Result<Arc<Looked>, Arc<FileError>>) {
        if let Some(importing) = &mut self.importing {
            importing.came(serial, looked);
        }
    }
}

/// What is said until something is refused.
const HELP: &str = "allowance: how far the blank stands past the model in mm, as 2 or 2,bottom=5,x+=10. up: the axis that faces up, or press a flat face of the model. solid: its number, in a file with several.";

/// What a face pressed offers.
const FACE_UP: &str = "make this face up";

/// The 3D view while a STEP file is being imported: the solid as it would
/// be, turned and inside its blank, and the face pressed with what it
/// offers. Nothing until there is something to show of the file.
pub fn scene(importing: &Importing, palette: Palette) -> Option<Element<'_, Message>> {
    let small = |word: String| text(word).size(STATUS).wrapping(Wrapping::None);
    let name = importing.step.file_name();
    let name = name.unwrap_or(importing.step.as_os_str()).to_string_lossy();
    let reading = format!("reading {name}\u{2026}");
    let card = |inside: Element<'static, Message>, bottom: bool| {
        container(opaque(
            container(inside)
                .padding([4, 8])
                .style(move |_| palette.card()),
        ))
        .padding(10)
        .width(Fill)
        .height(Fill)
        .align_x(Left)
        .align_y(if bottom { Bottom } else { iced::Top })
    };
    let (Some(shapes), Some(blank)) = (&importing.shapes, &importing.blank) else {
        let waiting = importing.awaited.is_some();
        return waiting.then(|| {
            container(small(reading).color(palette.quiet))
                .center(Fill)
                .into()
        });
    };
    let (centre, reach) = preview::seen(blank);
    let view = shader(Previewing {
        shapes,
        turn: preview::turn(importing.up),
        centre,
        reach,
        palette,
        press: |triangle| Message::Import(Act::Pressed(triangle)),
    })
    .width(Fill)
    .height(Fill);
    let mut scene = stack![view];
    if importing.awaited.is_some() {
        scene = scene.push(card(small(reading).color(palette.quiet).into(), false));
    }
    if let Some((face, up)) = importing.offered() {
        let said: Element<'static, Message> = match up {
            Ok(up) if up == importing.up => small(format!("{} faces up", face.id)).into(),
            Ok(_) => row![
                small(face.id.clone()).color(palette.quiet),
                button(small(FACE_UP.to_string()))
                    .on_press(Message::Import(Act::FaceUp))
                    .padding([1, 7])
                    .style(move |_, status| palette.small(true, status)),
            ]
            .spacing(6)
            .align_y(Center)
            .into(),
            Err(why) => small(why.to_string()).color(palette.fault).into(),
        };
        scene = scene.push(card(said, true));
    }
    Some(scene.into())
}

/// What is asked of an import, to fill in, and what begins it. `free` is
/// false while it is being done.
pub fn view(importing: &Importing, free: bool, palette: Palette) -> Element<'_, Message> {
    let small = |word: String| text(word).size(STATUS).wrapping(Wrapping::None);
    let quiet = |word: &str| small(word.to_string()).color(palette.quiet);
    let at_fault = importing.refused.as_ref().and_then(Refused::field);
    let typed = |field: Field, typed: &str, hint: &str, wide: f32| {
        let wrong = at_fault == Some(field);
        text_input(hint, typed)
            .id(field.id())
            .on_input_maybe(free.then_some(move |typed| Message::Import(Act::Typed(field, typed))))
            .on_submit(Message::Import(Act::Begin))
            .font(Font::MONOSPACE)
            .size(STATUS)
            .padding([2, 6])
            .width(wide)
            .style(move |_, status| palette.input(wrong, status))
    };
    let mut ups = row![quiet("up")].spacing(4).align_y(Center);
    for up in Up::ALL {
        let on = importing.up == up;
        ups = ups.push(
            button(small(up.word().to_string()))
                .on_press_maybe(free.then_some(Message::Import(Act::Up(up))))
                .padding([1, 6])
                .style(move |_, status| palette.switch(on, status)),
        );
    }
    let does = |word: &str, act: Act| {
        button(small(word.to_string()))
            .on_press_maybe(free.then_some(Message::Import(act)))
            .padding([1, 8])
            .style(move |_, status| palette.small(free, status))
    };
    let name = importing.step.file_name();
    let name = name.unwrap_or(importing.step.as_os_str()).to_string_lossy();
    let asked = row![
        small(name.into_owned())
            .font(Font::MONOSPACE)
            .color(palette.text),
        row![
            quiet("allowance"),
            typed(Field::Allowance, &importing.allowance, "none", 170.0)
        ]
        .spacing(6)
        .align_y(Center),
        ups,
        row![
            quiet("solid"),
            typed(Field::Solid, &importing.solid, "the only one", 90.0)
        ]
        .spacing(6)
        .align_y(Center),
        row![
            does("import\u{2026}", Act::Begin),
            does("cancel", Act::Abandon)
        ]
        .spacing(4),
    ]
    .spacing(14)
    .align_y(Center)
    .wrap()
    .vertical_spacing(6);
    let (said, colour) = match &importing.refused {
        Some(why) => (why.to_string(), palette.fault),
        None => (HELP.to_string(), palette.quiet),
    };
    let said = text(said)
        .size(STATUS)
        .color(colour)
        .wrapping(Wrapping::WordOrGlyph);
    // It stands over what is filled in, which stays where it is however long
    // what is said is.
    container(column![said, asked].spacing(5))
        .padding([6, 12])
        .width(Fill)
        .style(move |_| palette.status())
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remembered::Remembered;
    use crate::scene::Shapes;
    use crate::Show;
    use bedev_import::{Allowance, Setup};

    /// A window in which a STEP file was picked.
    fn picked() -> Window {
        let show = Show::Solids(Arc::new(Shapes(Vec::new())));
        let mut window = Window::new(show, Remembered::default());
        window.update(Message::File(Want::Model));
        assert_eq!(window.take_want(), Some(Want::Model));
        window.update(Message::Picked(PathBuf::from("a.step")));
        assert!(window.filing.is_none());
        window
    }

    fn act(window: &mut Window, act: Act) {
        window.update(Message::Import(act));
    }

    fn refused(window: &Window) -> Option<&Refused> {
        window.importing.as_ref()?.refused.as_ref()
    }

    #[test]
    fn what_is_left_as_it_was_is_what_the_command_takes_when_told_nothing() {
        let mut window = picked();
        act(&mut window, Act::Begin);
        let want = Want::Import {
            step: PathBuf::from("a.step"),
            setup: Setup::default(),
            allowance: Allowance::default(),
        };
        assert_eq!(window.take_want(), Some(want));
    }

    #[test]
    fn an_import_is_asked_for_as_it_is_said() {
        let mut window = picked();
        let typed = |field, typed: &str| Act::Typed(field, typed.to_string());
        act(&mut window, typed(Field::Allowance, " 2,bottom=5 "));
        act(&mut window, typed(Field::Solid, "2"));
        act(&mut window, Act::Up(Up::ZMinus));
        act(&mut window, Act::Begin);
        let want = Want::Import {
            step: PathBuf::from("a.step"),
            // The sidecar is told nothing of the blank.
            setup: Setup {
                solid: Some(2),
                up: Up::ZMinus,
                allowance: Allowance::default(),
            },
            allowance: Allowance::parse("2,bottom=5").unwrap(),
        };
        assert_eq!(window.take_want(), Some(want));
        // One that has begun is neither changed nor dropped.
        act(&mut window, Act::Up(Up::XPlus));
        act(&mut window, Act::Abandon);
        assert_eq!(window.importing.as_ref().unwrap().up, Up::ZMinus);
    }

    #[test]
    fn what_does_not_read_is_refused_where_it_was_typed_and_asks_for_nothing() {
        let mut window = picked();
        for (field, wrong) in [(Field::Allowance, "2,left=1"), (Field::Solid, "two")] {
            act(&mut window, Act::Typed(field, wrong.to_string()));
            act(&mut window, Act::Begin);
            assert_eq!(window.take_want(), None);
            assert_eq!(refused(&window).and_then(Refused::field), Some(field));
            let importing = window.importing.as_mut().unwrap();
            assert_eq!(importing.give, Some(field));
            // Typed over, it is refused no longer.
            act(&mut window, Act::Typed(field, String::new()));
            assert!(refused(&window).is_none());
        }
    }

    #[test]
    fn an_import_that_fails_is_still_there_to_be_said_otherwise() {
        let mut window = picked();
        act(&mut window, Act::Up(Up::YPlus));
        act(&mut window, Act::Begin);
        assert!(window.take_want().is_some());
        let why = ImportError::Refused {
            tool: "import_step.py",
            message: "2 solids".to_string(),
        };
        let why = FileError::Import(PathBuf::from("a.step"), why);
        window.update(Message::Unopened(Arc::new(why)));
        assert!(matches!(refused(&window), Some(Refused::Import(_))));
        assert!(window.unopened.is_none());
        let solid = Act::Typed(Field::Solid, "1".to_string());
        act(&mut window, solid);
        act(&mut window, Act::Begin);
        assert!(matches!(
            window.take_want(),
            Some(Want::Import { setup, .. }) if setup.solid == Some(1) && setup.up == Up::YPlus
        ));
        // Where to write it was not said: it is still there.
        window.update(Message::Filing(None));
        assert!(window.importing.is_some());
    }

    #[test]
    fn a_solid_the_sidecar_refuses_is_said_in_the_windows_words_where_it_is_typed() {
        let mut window = picked();
        let refuse = |window: &mut Window, asked, solids| {
            act(window, Act::Begin);
            assert!(window.take_want().is_some());
            let why = ImportError::Solid {
                tool: "import_step.py",
                asked,
                solids,
                message: "pick the part with --solid N".to_string(),
            };
            let why = FileError::Import(PathBuf::from("parts/a.step"), why);
            window.update(Message::Unopened(Arc::new(why)));
            let refused = refused(window).expect("it is refused");
            assert_eq!(refused.field(), Some(Field::Solid));
            assert_eq!(window.importing.as_ref().unwrap().give, Some(Field::Solid));
            refused.to_string()
        };
        // What the sidecar said, in the command's words, is not what is
        // said.
        let said = refuse(&mut window, None, 2);
        assert_eq!(
            said,
            "a.step holds 2 solids: say in solid which is the part, from 1 to 2"
        );
        act(&mut window, Act::Typed(Field::Solid, "5".to_string()));
        let said = refuse(&mut window, Some(5), 3);
        assert_eq!(
            said,
            "a.step holds no solid 5: say in solid which is the part, from 1 to 3"
        );
        let said = refuse(&mut window, Some(2), 1);
        assert_eq!(
            said,
            "a.step holds no solid 2: it holds one, so leave solid empty"
        );
        assert!(!said.contains("--solid"));
        // Typed over, it is refused no longer.
        act(&mut window, Act::Typed(Field::Solid, String::new()));
        assert!(refused(&window).is_none());
    }

    /// What the window shows of a file once the look last asked for
    /// comes as `preview`.
    fn shown(window: &mut Window, preview: bedev_import::Preview) -> Arc<Looked> {
        let look = window.take_look().expect("a look is asked for");
        let looked = Arc::new(Looked::of(preview));
        window.update(Message::Looked(look.serial, Ok(looked.clone())));
        looked
    }

    fn importing(window: &Window) -> &Importing {
        window.importing.as_ref().unwrap()
    }

    #[test]
    fn a_file_picked_is_looked_at_and_only_the_last_look_asked_for_is_shown() {
        let mut window = picked();
        let look = window.take_look().expect("it is looked at at once");
        assert_eq!(
            (look.step.as_path(), look.solid),
            (std::path::Path::new("a.step"), None)
        );
        assert!(window.take_look().is_none());
        assert!(importing(&window).shapes.is_none());
        // One asked for before it is nothing.
        let looked = Arc::new(Looked::of(crate::preview::tests::boxed()));
        window.update(Message::Looked(look.serial - 1, Ok(looked.clone())));
        assert!(importing(&window).shapes.is_none());
        window.update(Message::Looked(look.serial, Ok(looked.clone())));
        let importing = importing(&window);
        let shapes = importing.shapes.as_ref().expect("it is shown");
        assert!(Arc::ptr_eq(&shapes.0[preview::MODEL], &looked.model));
        assert_eq!(importing.blank, Some(looked.bare.bounds));
        assert!(window.importing.as_ref().unwrap().awaited.is_none());
    }

    #[test]
    fn up_turns_the_model_and_its_blank_and_the_allowance_grows_the_blank_at_once() {
        let mut window = picked();
        let looked = shown(&mut window, crate::preview::tests::boxed());
        let turned = looked.bare.turned(Up::YPlus).bounds;
        act(&mut window, Act::Up(Up::YPlus));
        assert_eq!(importing(&window).blank, Some(turned));
        let typed = |words: &str| Act::Typed(Field::Allowance, words.to_string());
        act(&mut window, typed("2,bottom=5"));
        let grown = turned.with(&Allowance::parse("2,bottom=5").unwrap());
        assert_eq!(importing(&window).blank, Some(grown));
        // The blank drawn is the blank said, and the model is not made
        // again.
        let shapes = importing(&window).shapes.clone().unwrap();
        assert_eq!(
            shapes.0[preview::BLANK].vertices,
            preview::blank(&grown).vertices
        );
        assert!(Arc::ptr_eq(&shapes.0[preview::MODEL], &looked.model));
        // Half typed, it stays the last that read; emptied, it is none.
        act(&mut window, typed("2,bott"));
        assert_eq!(importing(&window).blank, Some(grown));
        act(&mut window, typed(""));
        assert_eq!(importing(&window).blank, Some(turned));
        // Nothing is asked of the sidecar for any of it.
        assert!(window.take_look().is_none());
    }

    #[test]
    fn a_flat_face_pressed_is_offered_to_face_up_and_one_that_cannot_says_why() {
        let mut window = picked();
        let mut preview = crate::preview::tests::boxed();
        // The x- face leans, and the y- face is not flat.
        preview.faces[1].normal = Some(bedev_math::V3::new(-0.6, 0.0, 0.8));
        preview.faces[3].normal = None;
        preview.faces[3].surface = bedev_import::Surface::Cylinder;
        let looked = shown(&mut window, preview);
        // A triangle of the y+ face.
        act(&mut window, Act::Pressed(Some(5)));
        let (face, up) = importing(&window).offered().unwrap();
        assert_eq!((face.id.as_str(), up), ("F3", Ok(Up::YPlus)));
        let lit = &importing(&window).shapes.as_ref().unwrap().0[preview::LIT];
        assert_eq!(lit.vertices.len(), 6);
        assert_eq!(&lit.vertices[0][..3], &looked.model.vertices[12][..3]);
        act(&mut window, Act::FaceUp);
        assert_eq!(importing(&window).up, Up::YPlus);
        assert_eq!(
            importing(&window).blank,
            Some(looked.bare.turned(Up::YPlus).bounds)
        );
        act(&mut window, Act::Begin);
        assert!(matches!(
            window.take_want(),
            Some(Want::Import { setup, .. }) if setup.up == Up::YPlus
        ));
        window.update(Message::Filing(None));
        // A face that leans, or is not flat, says so and is not up.
        for (triangle, said) in [
            (
                2,
                "F2 faces (-0.6, 0, 0.8), along none of the model's axes, so it cannot face up",
            ),
            (6, "F4 is a cylinder and not flat, so it cannot face up"),
        ] {
            act(&mut window, Act::Pressed(Some(triangle)));
            let (_, up) = importing(&window).offered().unwrap();
            assert_eq!(up.unwrap_err().to_string(), said);
            act(&mut window, Act::FaceUp);
            assert_eq!(importing(&window).up, Up::YPlus);
        }
        // A press on nothing of it offers nothing.
        act(&mut window, Act::Pressed(None));
        assert!(importing(&window).offered().is_none());
        assert_eq!(importing(&window).shapes.as_ref().unwrap().0.len(), 2);
    }

    #[test]
    fn a_file_of_several_solids_says_so_and_shows_the_first_until_one_is_said() {
        let mut window = picked();
        let look = window.take_look().unwrap();
        let why = ImportError::Solid {
            tool: "import_step.py",
            asked: None,
            solids: 2,
            message: "pick the part with --solid N".to_string(),
        };
        let why = Arc::new(FileError::Import(PathBuf::from("a.step"), why));
        window.update(Message::Looked(look.serial, Err(why)));
        assert_eq!(
            refused(&window).and_then(Refused::field),
            Some(Field::Solid)
        );
        let mut first = crate::preview::tests::boxed();
        first.solids = 2;
        let look = window.take_look().expect("the first is looked at");
        assert_eq!(look.solid, Some(1));
        let looked = Arc::new(Looked::of(first.clone()));
        window.update(Message::Looked(look.serial, Ok(looked)));
        // Shown, it is still to be said.
        assert!(refused(&window).is_some());
        // The solid said is shown; the one shown again is not asked for.
        act(&mut window, Act::Typed(Field::Solid, "2".to_string()));
        assert_eq!(window.take_look().map(|look| look.solid), Some(Some(2)));
        act(&mut window, Act::Typed(Field::Solid, "1".to_string()));
        assert!(window.take_look().is_none());
        assert!(importing(&window).awaited.is_none());
        act(&mut window, Act::Typed(Field::Solid, "two".to_string()));
        assert!(window.take_look().is_none());
    }

    #[test]
    fn a_look_that_fails_is_said_where_a_failed_import_is() {
        let mut window = picked();
        let look = window.take_look().unwrap();
        let why = ImportError::Refused {
            tool: "import_step.py",
            message: "no solid in it".to_string(),
        };
        let why = Arc::new(FileError::Import(PathBuf::from("a.step"), why));
        window.update(Message::Looked(look.serial, Err(why)));
        assert!(matches!(refused(&window), Some(Refused::Import(_))));
        assert!(window.take_look().is_none());
        assert!(importing(&window).shapes.is_none());
    }

    #[test]
    fn escape_drops_an_import_that_has_not_begun() {
        use iced::keyboard::{key::Named, Key, Modifiers};
        let mut window = picked();
        let escape = Key::Named(Named::Escape);
        let look = window.take_look().unwrap();
        let epoch = window.aim_epoch;
        let said = window.key(&escape, Modifiers::empty(), true).unwrap();
        window.update(said);
        assert!(window.importing.is_none());
        assert!(window.key(&escape, Modifiers::empty(), true).is_none());
        // The project's view takes back the window's eye, and a look that
        // comes late is nothing.
        assert_ne!(window.aim_epoch, epoch);
        let looked = Arc::new(Looked::of(crate::preview::tests::boxed()));
        window.update(Message::Looked(look.serial, Ok(looked)));
        assert!(window.importing.is_none());
    }
}
