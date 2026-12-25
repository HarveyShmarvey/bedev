//! A project worked on from its files, under the window and the command
//! line alike: the project read with the machine it names, found beside
//! it, the names of the files a setup's program and sheet are written to,
//! files written whole or not at all,
//! the two files followed as they change, the project's runs planned one
//! at a time, keeping those a changed text leaves as they were, the
//! order of the work of watching the two files, what
//! checking says of them measured a piece at a time, and a panic on a
//! thread that works on a project caught where it happened. Nothing
//! here draws or prints.

mod caught;
mod check;
mod files;
mod follow;
mod plan;
mod watch;
mod write;

pub use caught::{caught, joined, Panicked};
pub use check::{Checking, SoFar, Unmeasured};
pub use files::{
    machine_beside, machine_file, one_file_each, open, program_name, sheet_name, NoFileName,
    NoMachine, NotOpened, OneFile, Opened, PROGRAM, SHEET,
};
pub use follow::{machine_stamp, stamp, Followed, Look, MachineStamp, Stamp, SETTLE};
pub use plan::{Begun, Held, LoadError, Plans, Whole};
pub use watch::{Came, Turns, Work};
pub use write::{copy_into, create, replace, write_making, write_whole, NotCopied, NotWritten};
