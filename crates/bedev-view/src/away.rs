//! What the thread that draws lets go of is let go of on a thread of its
//! own: freeing a part's shapes, paths and program can take longer than a
//! frame may.
//!
//! What is handed over is kept a moment before it is let go, so that the
//! copies a frame still holds of it, such as the shapes the frame before
//! handed to the graphics card, are let go first, and the last copy is the
//! one let go here.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// How long what is handed over is kept before it is let go.
const KEPT: Duration = Duration::from_millis(500);

type Held = Box<dyn Send>;

/// Lets go of `value` on the thread that frees, a moment from now. Where
/// there is no such thread it is let go of here.
pub(crate) fn away<T: Send + 'static>(value: T) {
    static BIN: OnceLock<Option<Sender<(Instant, Held)>>> = OnceLock::new();
    let bin = BIN.get_or_init(|| {
        let (hand, taken) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("bedev frees".to_string())
            .spawn(move || free(&taken));
        spawned.ok().map(|_| hand)
    });
    let held: Held = Box::new(value);
    if let Some(bin) = bin {
        // A thread that has ended hands it back, to be let go of here.
        let _ = bin.send((Instant::now() + KEPT, held));
    }
}

/// Lets go of what comes once its moment has come, in the order it came.
fn free(taken: &Receiver<(Instant, Held)>) {
    let mut waiting = std::collections::VecDeque::new();
    loop {
        let next = waiting.front().map(|(at, _): &(Instant, Held)| *at);
        let came = match next {
            Some(at) => taken.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => taken.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match came {
            Ok(held) => waiting.push_back(held),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let now = Instant::now();
        while waiting.front().is_some_and(|(at, _)| *at <= now) {
            drop(waiting.pop_front());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn what_is_handed_over_is_let_go_of_off_this_thread_after_a_moment() {
        struct Marks(Arc<std::sync::Mutex<Option<std::thread::ThreadId>>>);
        impl Drop for Marks {
            fn drop(&mut self) {
                *self.0.lock().unwrap() = Some(std::thread::current().id());
            }
        }
        let freed = Arc::new(std::sync::Mutex::new(None));
        away(Marks(freed.clone()));
        assert_eq!(*freed.lock().unwrap(), None, "kept a moment");
        let began = Instant::now();
        while freed.lock().unwrap().is_none() {
            assert!(began.elapsed() < KEPT * 20, "never let go of");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_ne!(*freed.lock().unwrap(), Some(std::thread::current().id()));
    }
}
