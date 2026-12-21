//! How a STEP file that was picked is to be imported: how far the blank
//! stands past the model, which way is up and which solid is the part, in
//! the words `cargo bedev import` takes and with its defaults. It stands
//! over the strip at the window's foot until the project is opened, so
//! what was refused is typed over where it was typed.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use bedev_import::{Asking, ImportError, OptionError, Options, Up};
use iced::advanced::widget::operation::focusable::focus;
use iced::advanced::widget::{Id, Operation};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, text, text_input};
use iced::{Center, Element, Fill, Font};

use crate::file::{FileError, Want};
use crate::palette::Palette;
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
    /// Why it was not imported, if it was tried as it is said.
    refused: Option<Refused>,
    /// What is to be given the keyboard at the next frame.
    give: Option<Field>,
}

/// What is done to an import that is being asked for.
#[derive(Debug, Clone)]
pub enum Act {
    /// What is typed here is now this.
    Typed(Field, String),
    /// This axis of the model is up.
    Up(Up),
    /// Import it.
    Begin,
    /// Import nothing.
    Abandon,
}

impl Importing {
    /// A file to be imported as the command does when it is told nothing
    /// more.
    pub fn of(step: PathBuf) -> Self {
        Self {
            step,
            allowance: String::new(),
            up: Up::default(),
            solid: String::new(),
            refused: None,
            give: Some(Field::Allowance),
        }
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
                match field {
                    Field::Allowance => importing.allowance = typed,
                    Field::Solid => importing.solid = typed,
                }
                importing.refused = None;
            }
            Act::Up(up) => {
                importing.up = up;
                importing.refused = None;
            }
            Act::Begin => match importing.want() {
                Ok(want) => {
                    importing.refused = None;
                    self.update(Message::File(want));
                }
                Err(why) => importing.refuse(why),
            },
            Act::Abandon => self.importing = None,
        }
    }
}

/// What is said until something is refused.
const HELP: &str = "allowance: how far the blank stands past the model in mm, as 2 or 2,bottom=5,x+=10. solid: its number, in a file with several.";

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

    #[test]
    fn escape_drops_an_import_that_has_not_begun() {
        use iced::keyboard::{key::Named, Key, Modifiers};
        let mut window = picked();
        let escape = Key::Named(Named::Escape);
        let said = window.key(&escape, Modifiers::empty(), true).unwrap();
        window.update(said);
        assert!(window.importing.is_none());
        assert!(window.key(&escape, Modifiers::empty(), true).is_none());
    }
}
