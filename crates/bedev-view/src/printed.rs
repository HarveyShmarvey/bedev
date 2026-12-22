//! What the thread that draws prints is printed on a thread of its own:
//! a line written to a terminal or a file can wait longer than a frame
//! may, and the frames a second are printed every second.
//!
//! The lines are printed in the order they were handed over, and the
//! window waits for the last of them before it ends.

use std::io::Write;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::OnceLock;

/// What is handed to the thread that prints.
enum Handed {
    /// A line to print.
    Line(String),
    /// Every line handed over before this is printed: say so.
    Printed(Sender<()>),
}

/// Hands lines to a thread that writes them.
struct Printer(Sender<Handed>);

impl Printer {
    /// A printer that writes to `out`. Nothing where its thread cannot
    /// be made.
    fn to(mut out: impl Write + Send + 'static) -> Option<Printer> {
        let (hand, taken) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("bedev prints".to_string())
            .spawn(move || write(&taken, &mut out));
        spawned.ok().map(|_| Printer(hand))
    }

    /// Hands a line over. A line no thread takes is handed back.
    fn print(&self, line: String) -> Result<(), String> {
        self.0
            .send(Handed::Line(line))
            .map_err(|back| match back.0 {
                Handed::Line(line) => line,
                Handed::Printed(_) => String::new(),
            })
    }

    /// Waits until every line handed over is written.
    fn finish(&self) {
        let (done, printed) = mpsc::channel();
        if self.0.send(Handed::Printed(done)).is_ok() {
            // A thread that has ended lets go of its end, and the wait
            // is over.
            let _ = printed.recv();
        }
    }
}

/// Writes what comes, in the order it came. A line that cannot be
/// written is let go of, as a line printed to a terminal that is gone is.
fn write(taken: &Receiver<Handed>, out: &mut impl Write) {
    for handed in taken {
        match handed {
            Handed::Line(line) => {
                let _ = writeln!(out, "{line}");
            }
            Handed::Printed(done) => {
                let _ = out.flush();
                let _ = done.send(());
            }
        }
    }
}

/// The printer of the window's own lines, to where a program prints.
fn printer() -> Option<&'static Printer> {
    static PRINTER: OnceLock<Option<Printer>> = OnceLock::new();
    PRINTER
        .get_or_init(|| Printer::to(std::io::stdout()))
        .as_ref()
}

/// Prints a line, off this thread. Where there is no thread to print it,
/// it is printed here, as it is under a test, which keeps what its own
/// thread prints.
pub(crate) fn print(line: String) {
    let unprinted = match printer().filter(|_| !cfg!(test)) {
        Some(printer) => printer.print(line).err(),
        None => Some(line),
    };
    if let Some(line) = unprinted {
        println!("{line}");
    }
}

/// Waits until every line handed to [`print`] is printed.
pub(crate) fn finish() {
    if let Some(printer) = printer() {
        printer.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::thread::ThreadId;

    /// What was written, and the threads that wrote it.
    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<(Vec<u8>, Vec<ThreadId>)>>);

    impl Write for Kept {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let mut kept = self.0.lock().unwrap();
            kept.0.extend_from_slice(bytes);
            kept.1.push(std::thread::current().id());
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn lines_are_written_in_their_order_off_this_thread_and_waited_for() {
        let kept = Kept::default();
        let printer = Printer::to(kept.clone()).expect("a thread");
        for line in 0..200 {
            printer
                .print(format!("line {line}"))
                .expect("a thread takes it");
        }
        printer.finish();
        let (written, by) = kept.0.lock().unwrap().clone();
        let lines: String = (0..200).map(|line| format!("line {line}\n")).collect();
        assert_eq!(String::from_utf8(written).unwrap(), lines);
        assert!(by.iter().all(|by| *by != std::thread::current().id()));
    }
}
