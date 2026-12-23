//! A panic on a thread that works for the window, caught where it
//! happened: the thread goes on to its next piece of work, and what it was
//! doing is handed over as having failed, with what the panic said.

pub use bedev_session::{caught, joined, Panicked};
