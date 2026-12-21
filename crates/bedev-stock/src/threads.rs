//! Work done side by side, on at most half the threads the computer runs
//! at once.
//!
//! The other half is left to whatever else runs, a window drawing among
//! them: a window whose drawing has to wait for a core waits frames for
//! it. The threads are counted for the whole process, so work started
//! from inside work done side by side, or from two threads at once, does
//! not take more between them.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// How many threads at most do the work given at once, counting the
/// threads that give it: half the threads the computer runs at once, and
/// at least one.
pub fn most_threads() -> usize {
    static MOST: OnceLock<usize> = OnceLock::new();
    *MOST.get_or_init(|| {
        std::thread::available_parallelism()
            .map_or(1, |n| n.get() / 2)
            .max(1)
    })
}

/// How many threads are working for a thread that gave work, over the
/// whole process.
static HELPING: AtomicUsize = AtomicUsize::new(0);

/// Threads taken from [`HELPING`], given back when this is dropped.
struct Helpers(usize);

impl Helpers {
    /// As many threads as are free, up to `wanted`, so that the threads
    /// helping are never more than [`most_threads`] less one.
    fn take(wanted: usize) -> Helpers {
        let free = most_threads() - 1;
        let mut helping = HELPING.load(Ordering::Relaxed);
        loop {
            let taken = wanted.min(free.saturating_sub(helping));
            if taken == 0 {
                return Helpers(0);
            }
            match HELPING.compare_exchange_weak(
                helping,
                helping + taken,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Helpers(taken),
                Err(now) => helping = now,
            }
        }
    }
}

impl Drop for Helpers {
    fn drop(&mut self) {
        HELPING.fetch_sub(self.0, Ordering::Relaxed);
    }
}

/// Does `count` pieces of work, each by its number from zero, and gives
/// what each gave in the order of their numbers. The thread that gives
/// the work does some of it, and threads that are free under
/// [`most_threads`] help. With none free it does all of it.
pub fn side_by_side<T: Send>(count: usize, piece: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let helpers = Helpers::take(count.saturating_sub(1));
    if helpers.0 == 0 {
        return (0..count).map(piece).collect();
    }
    let next = AtomicUsize::new(0);
    let one = || {
        let mut did = Vec::new();
        loop {
            let n = next.fetch_add(1, Ordering::Relaxed);
            if n >= count {
                return did;
            }
            did.push((n, piece(n)));
        }
    };
    let mut did: Vec<(usize, T)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..helpers.0).map(|_| scope.spawn(one)).collect();
        let mine = one();
        workers
            .into_iter()
            .flat_map(|w| {
                w.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .chain(mine)
            .collect()
    });
    drop(helpers);
    did.sort_by_key(|(n, _)| *n);
    did.into_iter().map(|(_, done)| done).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::time::Duration;

    #[test]
    fn every_piece_in_the_order_of_its_number() {
        let did = side_by_side(1000, |n| n * 3);
        assert_eq!(did, (0..1000).map(|n| n * 3).collect::<Vec<_>>());
        assert!(side_by_side(0, |n| n).is_empty());
    }

    #[test]
    fn never_more_threads_than_the_most() {
        thread_local! {
            static DEPTH: Cell<usize> = const { Cell::new(0) };
        }
        let working = AtomicUsize::new(0);
        let most_seen = AtomicUsize::new(0);
        // Counts the threads doing a piece, however deep.
        let busy = |work: &dyn Fn()| {
            if DEPTH.get() == 0 {
                let now = working.fetch_add(1, Ordering::SeqCst) + 1;
                most_seen.fetch_max(now, Ordering::SeqCst);
            }
            DEPTH.set(DEPTH.get() + 1);
            work();
            DEPTH.set(DEPTH.get() - 1);
            if DEPTH.get() == 0 {
                working.fetch_sub(1, Ordering::SeqCst);
            }
        };
        let did = side_by_side(64, |n| {
            busy(&|| std::thread::sleep(Duration::from_millis(1)));
            busy(&|| {
                let got = side_by_side(4, |m| {
                    busy(&|| std::thread::sleep(Duration::from_millis(1)));
                    m
                });
                assert_eq!(got, [0, 1, 2, 3]);
            });
            n
        });
        assert_eq!(did, (0..64).collect::<Vec<_>>());
        assert!(most_seen.load(Ordering::SeqCst) <= most_threads());
    }
}
