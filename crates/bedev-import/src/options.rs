//! How a person asks for a STEP file to be imported, as it is typed: the
//! allowance, the axis that is up and the solid, each written as it is
//! after its flag of `cargo bedev import`.

use std::fmt;

use crate::{Allowance, AllowanceError, Setup, Up};

/// One of the things a person says of how a STEP file is imported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    /// How far the blank stands past the model.
    Allowance,
    /// Which axis of the model points up.
    Up,
    /// Which solid of the file is the part.
    Solid,
}

/// How a STEP file is to be imported. The default is what is imported
/// when nothing is said.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Options {
    /// How the model sits.
    pub setup: Setup,
    /// How far the blank stands past the model.
    pub allowance: Allowance,
}

/// Why what was typed for one of the options does not say it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionError {
    Allowance(AllowanceError),
    /// What is typed is not one of the six axes' words.
    Up(String),
    /// What is typed is no solid's number.
    Solid(String),
}

impl OptionError {
    /// Which of the options it is about.
    pub fn asking(&self) -> Asking {
        match self {
            OptionError::Allowance(_) => Asking::Allowance,
            OptionError::Up(_) => Asking::Up,
            OptionError::Solid(_) => Asking::Solid,
        }
    }
}

impl fmt::Display for OptionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OptionError::Allowance(e) => write!(f, "{e}"),
            OptionError::Up(typed) => {
                let words: Vec<String> = Up::ALL
                    .iter()
                    .map(|up| format!("`{}`", up.word()))
                    .collect();
                let (last, most) = words.split_last().expect("six axes");
                write!(
                    f,
                    "`{typed}` is no axis: it is one of {} or {last}",
                    most.join(", ")
                )
            }
            OptionError::Solid(typed) => write!(
                f,
                "`{typed}` is no solid: give its number in the file, counted from 1"
            ),
        }
    }
}

impl std::error::Error for OptionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            OptionError::Allowance(e) => Some(e),
            OptionError::Up(_) | OptionError::Solid(_) => None,
        }
    }
}

impl Options {
    /// Takes in what was typed for one of the options, written as it is
    /// after its flag. What is refused leaves the options as they were.
    pub fn read(&mut self, asking: Asking, typed: &str) -> Result<(), OptionError> {
        match asking {
            Asking::Allowance => {
                self.allowance = Allowance::parse(typed).map_err(OptionError::Allowance)?;
            }
            Asking::Up => {
                let up = Up::from_word(typed);
                self.setup.up = up.ok_or_else(|| OptionError::Up(typed.to_string()))?;
            }
            Asking::Solid => {
                let solid = typed.parse::<u32>();
                let solid = solid.map_err(|_| OptionError::Solid(typed.to_string()))?;
                self.setup.solid = Some(solid);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_option_is_read_as_it_is_typed_after_its_flag() {
        let mut options = Options::default();
        options.read(Asking::Up, "z-").unwrap();
        options.read(Asking::Solid, "2").unwrap();
        options.read(Asking::Allowance, "2,bottom=5").unwrap();
        assert_eq!(options.setup.up, Up::ZMinus);
        assert_eq!(options.setup.solid, Some(2));
        assert_eq!(options.setup.allowance, Allowance::default());
        assert_eq!(options.allowance, Allowance::parse("2,bottom=5").unwrap());

        let kept = options;
        for (asking, typed) in [
            (Asking::Up, "q+"),
            (Asking::Up, " z-"),
            (Asking::Solid, "x"),
            (Asking::Solid, "-1"),
            (Asking::Solid, ""),
            (Asking::Allowance, "-2"),
        ] {
            let refused = options.read(asking, typed).unwrap_err();
            assert_eq!(refused.asking(), asking, "{typed}");
            assert_eq!(options, kept, "{typed}");
        }
        assert_eq!(
            options.read(Asking::Allowance, "-2"),
            Err(OptionError::Allowance(AllowanceError::Word(
                "-2".to_string()
            )))
        );
        assert_eq!(
            OptionError::Up("q+".to_string()).to_string(),
            "`q+` is no axis: it is one of `x+`, `x-`, `y+`, `y-`, `z+` or `z-`"
        );
    }
}
