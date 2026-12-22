//! A panic on a thread that works for the window, caught where it
//! happened: the thread goes on to its next piece of work, and what it was
//! doing is handed over as having failed, with what the panic said.

use std::any::Any;
use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Work that panicked, with what the panic said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panicked(pub String);

impl fmt::Display for Panicked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "bedev itself failed here, which is no fault of the file: {}",
            self.0
        )
    }
}

impl std::error::Error for Panicked {}

impl Panicked {
    /// What a panic said, from what it was raised with.
    pub fn of(raised: &(dyn Any + Send)) -> Panicked {
        let said = raised
            .downcast_ref::<&str>()
            .map(|said| said.to_string())
            .or_else(|| raised.downcast_ref::<String>().cloned());
        Panicked(said.unwrap_or_else(|| "a panic that said nothing".to_string()))
    }
}

/// Does `work`, and gives what it gave, or what it said if it panicked.
/// What `work` was changing when it panicked is left as it was then, so it
/// is for work that changes what it holds only once it is done.
pub fn caught<T>(work: impl FnOnce() -> T) -> Result<T, Panicked> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|raised| Panicked::of(&*raised))
}

/// What a thread that was waited for gave, or what it said if it panicked.
pub fn joined<T>(thread: std::thread::JoinHandle<T>) -> Result<T, Panicked> {
    thread.join().map_err(|raised| Panicked::of(&*raised))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_caught_with_what_it_said() {
        assert_eq!(caught(|| 3), Ok(3));
        let literal: Result<(), _> = caught(|| panic!("no such run"));
        assert_eq!(literal, Err(Panicked("no such run".to_string())));
        let made: Result<(), _> = caught(|| panic!("run {}", 4));
        assert_eq!(made, Err(Panicked("run 4".to_string())));
        let thread = std::thread::spawn(|| panic!("off the thread"));
        assert_eq!(joined(thread), Err(Panicked("off the thread".to_string())));
    }
}
