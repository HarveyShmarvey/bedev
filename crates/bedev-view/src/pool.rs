//! Room on the graphics card that is kept when the shape it held is let
//! go of, and given to the next shape it is large enough for: asking the
//! card for room now and then takes longer than a frame may, and the
//! stocks of a run played, or of runs gone through, come and go all the
//! time.
//!
//! Room is made a little larger than what is asked, in steps, so that
//! what one shape leaves fits another of about its size. What is kept is
//! bounded: past [`HELD`] bytes or [`MOST`] pieces the oldest is handed
//! back to be let go of. The stocks of two runs played one after
//! the other can be some 90 MiB in some 2000 pieces, which the bounds
//! hold.

use std::collections::VecDeque;

/// The most bytes of room kept for shapes to come.
pub(crate) const HELD: u64 = 128 << 20;

/// The most pieces of room kept, however small.
pub(crate) const MOST: usize = 8192;

/// The least room made: smaller shapes share one step.
const LEAST: u64 = 256;

/// What a piece of room is for: one kind is never given for the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum For {
    Vertices,
    Indices,
}

/// The room made for a shape of so many bytes: the next of four steps to
/// each doubling, so never more than a quarter over what is asked.
pub(crate) fn rounded(bytes: u64) -> u64 {
    let bytes = bytes.max(LEAST);
    let step = 1u64 << (bytes.ilog2().saturating_sub(2));
    bytes.next_multiple_of(step)
}

/// Pieces of room kept, each with what it is for and how many bytes it
/// is, the oldest first.
#[derive(Debug)]
pub(crate) struct Pool<B> {
    kept: VecDeque<(For, u64, B)>,
    bytes: u64,
}

impl<B> Default for Pool<B> {
    fn default() -> Self {
        Pool {
            kept: VecDeque::new(),
            bytes: 0,
        }
    }
}

impl<B> Pool<B> {
    /// Room for `bytes` of this kind, if a piece is kept that is large
    /// enough and not more than twice what is asked: the smallest such.
    pub(crate) fn take(&mut self, of: For, bytes: u64) -> Option<B> {
        let fits =
            |kept: &(For, u64, B)| kept.0 == of && (bytes..=bytes.max(LEAST) * 2).contains(&kept.1);
        let at = (0..self.kept.len())
            .filter(|at| fits(&self.kept[*at]))
            .min_by_key(|at| self.kept[*at].1)?;
        let (_, size, room) = self.kept.remove(at)?;
        self.bytes -= size;
        Some(room)
    }

    /// Keeps a piece of room of `bytes`. What is handed back is to be let
    /// go of: the oldest pieces, as many as keep what is held within its
    /// bounds, or the piece itself when it alone is past them.
    pub(crate) fn give(&mut self, of: For, bytes: u64, room: B) -> Vec<B> {
        if bytes > HELD {
            return vec![room];
        }
        self.kept.push_back((of, bytes, room));
        self.bytes += bytes;
        let mut gone = Vec::new();
        while self.bytes > HELD || self.kept.len() > MOST {
            let Some((_, size, room)) = self.kept.pop_front() else {
                break;
            };
            self.bytes -= size;
            gone.push(room);
        }
        gone
    }

    /// How many bytes of room are kept.
    #[cfg(test)]
    fn bytes(&self) -> u64 {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_is_made_in_steps_never_a_quarter_over_what_is_asked() {
        assert_eq!(rounded(0), 256);
        assert_eq!(rounded(256), 256);
        assert_eq!(rounded(257), 320);
        assert_eq!(rounded(1 << 20), 1 << 20);
        assert_eq!(rounded((1 << 20) + 1), (1 << 20) + (1 << 18));
        for bytes in [300u64, 1000, 4097, 123_456, 9_999_999, 1 << 30] {
            let room = rounded(bytes);
            assert!(room >= bytes && room * 4 <= bytes * 5, "{bytes} {room}");
            assert_eq!(room % 4, 0, "the card takes whole numbers of four bytes");
            // Room made for a shape is the room made for one of its size.
            assert_eq!(rounded(room), room);
        }
    }

    #[test]
    fn room_let_go_of_is_given_to_the_next_shape_it_is_large_enough_for() {
        let mut pool = Pool::default();
        assert!(pool.take(For::Vertices, 1000).is_none());
        assert!(pool.give(For::Vertices, 4096, "large").is_empty());
        assert!(pool.give(For::Vertices, 1280, "small").is_empty());
        assert!(pool.give(For::Indices, 1024, "indices").is_empty());
        // Never room of the other kind, nor room too small.
        assert_eq!(pool.take(For::Indices, 1100), None);
        // The smallest that is large enough.
        assert_eq!(pool.take(For::Vertices, 1000), Some("small"));
        // Not room more than twice what is asked, which would be wasted.
        assert_eq!(pool.take(For::Vertices, 1000), None);
        assert_eq!(pool.take(For::Vertices, 4000), Some("large"));
        assert_eq!(pool.take(For::Indices, 1024), Some("indices"));
        assert_eq!(pool.bytes(), 0);
    }

    #[test]
    fn what_is_kept_is_bounded_and_the_oldest_goes_first() {
        let mut pool = Pool::default();
        let piece = HELD / 4;
        for name in 0..4 {
            assert!(pool.give(For::Vertices, piece, name).is_empty());
        }
        assert_eq!(pool.bytes(), HELD);
        // One more than the bound holds: the oldest is handed back.
        assert_eq!(pool.give(For::Vertices, piece, 4), vec![0]);
        assert_eq!(pool.bytes(), HELD);
        // A piece larger than the bound is never kept.
        assert_eq!(pool.give(For::Indices, HELD + 4, 5), vec![5]);
        assert_eq!(pool.bytes(), HELD);
        // Nor more pieces than the bound on them, however small.
        let mut pool = Pool::default();
        let gone: usize = (0..MOST + 10)
            .map(|name| pool.give(For::Indices, 256, name).len())
            .sum();
        assert_eq!(gone, 10);
        assert_eq!(pool.bytes(), 256 * MOST as u64);
    }
}
