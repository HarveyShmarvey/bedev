//! The stock part of the way through a run, as the 3D view shows it while
//! the run is played: a ladder of rungs, each the stock's surface after
//! some of the run's steps.
//!
//! A surface is kept in blocks, and a rung names the blocks it is made
//! of. A block the steps between two rungs did not reach is one shape,
//! named by both, so a ladder holds little more than what the run cut.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};

use bedev_project::through;
use bedev_stock::{StockError, SurfacePiece, SurfacePieces};

use crate::caught::{caught, Panicked};
use crate::play::Played;
use crate::scene::Shape;

/// The most rungs a ladder has.
pub const RUNGS: usize = 64;

/// How many of the stock's bricks, of eight cells each, lie along the edge
/// of a block.
const BRICKS: usize = 4;

/// One rung as it is made: the stock's surface once the tool has come to
/// a place along the run's path.
#[derive(Debug)]
pub struct Rung {
    /// Where along the path, in steps from its first.
    pub at: f64,
    /// The blocks no rung before it has, in the order they are counted
    /// from: the first of a ladder's first rung is block nought.
    pub new: Vec<Arc<Shape>>,
    /// Every block of the rung, by its count.
    pub blocks: Vec<u32>,
    /// How many rungs are still to come.
    pub left: usize,
}

/// One block of a rung: the pieces of the stock's surface it was made of,
/// and its count among the ladder's blocks.
struct Block {
    pieces: Vec<Arc<SurfacePiece>>,
    count: u32,
}

/// Several pieces of a stock's surface as one shape. A vertex two pieces
/// share stands in both, at the same place.
fn merged(pieces: &[Arc<SurfacePiece>]) -> Shape {
    let mut shape = Shape {
        lines: false,
        vertices: Vec::with_capacity(pieces.iter().map(|p| p.verts.len()).sum()),
        indices: Vec::with_capacity(pieces.iter().map(|p| p.tris.len() * 3).sum()),
    };
    for piece in pieces {
        let first = shape.vertices.len() as u32;
        let vertices = piece.verts.iter().zip(&piece.normals);
        shape.vertices.extend(vertices.map(|(v, n)| {
            [
                v.x as f32, v.y as f32, v.z as f32, n.x as f32, n.y as f32, n.z as f32,
            ]
        }));
        let corners = piece.tris.iter().flatten();
        shape.indices.extend(corners.map(|corner| first + corner));
    }
    shape
}

/// Makes the rungs of a run's ladder, from the first up, and hands each
/// to `each` as it is made. Each is cut from the one before it, and its
/// surface is read only where that cut reached. Stops when `each` says
/// no.
pub fn make(
    played: &Played,
    most: usize,
    each: &mut dyn FnMut(Rung) -> bool,
) -> Result<(), StockError> {
    let rungs = played.rungs(most);
    let mut stock = played.before.clone();
    let mut done = 0.0;
    let mut surface: Option<SurfacePieces> = None;
    let mut blocks: BTreeMap<[usize; 3], Block> = BTreeMap::new();
    let mut count = 0;
    for (made, at) in rungs.iter().enumerate() {
        // The tool at the first step has gone through one step.
        let steps = at + 1.0;
        let later = through(&played.tool, &played.path, &stock, done, steps)?;
        let changed = later.changed_from(&stock);
        let pieces = later.surface_pieces(surface.as_ref().map(|earlier| (earlier, &changed)));

        let mut now: BTreeMap<[usize; 3], Vec<Arc<SurfacePiece>>> = BTreeMap::new();
        for (brick, piece) in &pieces.pieces {
            if !piece.tris.is_empty() {
                let block = brick.map(|cell| cell / (8 * BRICKS));
                now.entry(block).or_default().push(piece.clone());
            }
        }
        let mut rung = Rung {
            at: *at,
            new: Vec::new(),
            blocks: Vec::with_capacity(now.len()),
            left: rungs.len() - made - 1,
        };
        blocks.retain(|block, _| now.contains_key(block));
        for (block, pieces) in now {
            let same = |was: &Block| {
                was.pieces.len() == pieces.len()
                    && was
                        .pieces
                        .iter()
                        .zip(&pieces)
                        .all(|(a, b)| Arc::ptr_eq(a, b))
            };
            if !blocks.get(&block).is_some_and(same) {
                rung.new.push(Arc::new(merged(&pieces)));
                blocks.insert(block, Block { pieces, count });
                count += 1;
            }
            rung.blocks.push(blocks[&block].count);
        }
        if !each(rung) {
            break;
        }
        (stock, done, surface) = (later, steps, Some(pieces));
    }
    Ok(())
}

/// The bytes a shape is on the graphics card.
pub fn bytes(shape: &Shape) -> usize {
    std::mem::size_of_val(shape.vertices.as_slice())
        + std::mem::size_of_val(shape.indices.as_slice())
}

/// A rung made of a run's ladder, or why the run could not be cut
/// through and no more will be.
#[derive(Debug)]
pub struct Made {
    pub of: Arc<Played>,
    pub rung: Result<Rung, Unmade>,
}

/// Why a ladder has no more rungs to come.
#[derive(Debug, Clone, PartialEq)]
pub enum Unmade {
    /// The run could not be cut through.
    Stock(StockError),
    /// What was making the rungs panicked.
    Panicked(Panicked),
}

impl std::fmt::Display for Unmade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unmade::Stock(_) => write!(f, "the stock could not be cut through"),
            Unmade::Panicked(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Unmade {}

/// A ladder to make.
pub struct Job {
    pub of: Arc<Played>,
    /// True once nothing holds the ladder any more.
    pub dropped: Arc<AtomicBool>,
}

/// What makes the rungs of a run's ladder, as [`make`] does.
type Making = fn(&Played, usize, &mut dyn FnMut(Rung) -> bool) -> Result<(), StockError>;

/// The thread that makes ladders, one after another.
pub struct Maker {
    jobs: Option<mpsc::Sender<Job>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Maker {
    /// Starts the thread. Each rung of each ladder handed to it is given
    /// to `send` as it is made, until `send` says no.
    pub fn spawn(send: impl FnMut(Made) -> bool + Send + 'static) -> Self {
        Self::spawn_making(make, send)
    }

    /// As [`Maker::spawn`], with each ladder's rungs made by `make`. A
    /// ladder whose making panics is handed over as one with no more rungs
    /// to come, and the ladder asked for next is made.
    fn spawn_making(make: Making, mut send: impl FnMut(Made) -> bool + Send + 'static) -> Self {
        let (jobs, asked) = mpsc::channel::<Job>();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = thread::spawn(move || {
            for job in asked {
                let wanted =
                    || !stopped.load(Ordering::Relaxed) && !job.dropped.load(Ordering::Relaxed);
                if !wanted() {
                    continue;
                }
                let made = caught(|| {
                    make(&job.of, RUNGS, &mut |rung| {
                        let made = Made {
                            of: job.of.clone(),
                            rung: Ok(rung),
                        };
                        wanted() && send(made)
                    })
                });
                let made = match made {
                    Ok(made) => made.map_err(Unmade::Stock),
                    Err(panicked) => Err(Unmade::Panicked(panicked)),
                };
                if let Err(why) = made {
                    send(Made {
                        of: job.of.clone(),
                        rung: Err(why),
                    });
                }
            }
        });
        Self {
            jobs: Some(jobs),
            stop,
            thread: Some(thread),
        }
    }

    pub fn send(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            // The thread ends only when this is dropped.
            let _ = jobs.send(job);
        }
    }
}

/// A ladder half made is left as it is, and the thread is let go.
impl Drop for Maker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        drop(self.jobs.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The rungs made so far of one run's ladder.
#[derive(Debug)]
pub struct Ladder {
    pub of: Arc<Played>,
    /// Every block of every rung, in the order they are counted.
    pub blocks: Vec<Arc<Shape>>,
    /// The rungs, from the first up.
    pub rungs: Vec<Standing>,
    /// How many rungs are still to come.
    pub left: usize,
    /// Why no more rungs are to come, when the run could not be cut
    /// through.
    pub failed: Option<Unmade>,
    /// Set when the ladder is let go, so that no more of it is made.
    dropped: Arc<AtomicBool>,
}

impl Drop for Ladder {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::Relaxed);
    }
}

/// One rung of a ladder.
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    /// Where along the run's path, in steps from its first.
    pub at: f64,
    /// The rung's blocks, by their count.
    pub blocks: Arc<[u32]>,
    /// How many of the ladder's blocks are counted up to the last of this
    /// rung's own.
    pub needs: usize,
}

impl Ladder {
    /// A ladder with no rung made yet.
    pub fn of(played: Arc<Played>) -> Ladder {
        Ladder {
            left: played.rungs(RUNGS).len(),
            of: played,
            blocks: Vec::new(),
            rungs: Vec::new(),
            failed: None,
            dropped: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Lets go of the ladder: no more of it is made from now on, and its
    /// blocks are freed off this thread.
    pub fn let_go(mut self) {
        crate::away::away(std::mem::take(&mut self.blocks));
    }

    /// What asks for the ladder's rungs to be made.
    pub fn job(&self) -> Job {
        Job {
            of: self.of.clone(),
            dropped: self.dropped.clone(),
        }
    }

    /// Takes in what was made. A rung of another run's ladder, or one
    /// that does not come next, is not this ladder's.
    pub fn take(&mut self, made: &Made) {
        if !Arc::ptr_eq(&self.of, &made.of) {
            return;
        }
        let rung = match &made.rung {
            Ok(rung) => rung,
            Err(why) => {
                self.failed = Some(why.clone());
                self.left = 0;
                return;
            }
        };
        let counted = self.blocks.len() + rung.new.len();
        let known = rung.blocks.iter().all(|block| (*block as usize) < counted);
        let rises = self.rungs.last().is_none_or(|last| last.at < rung.at);
        if !(known && rises) {
            return;
        }
        self.blocks.extend(rung.new.iter().cloned());
        self.rungs.push(Standing {
            at: rung.at,
            blocks: rung.blocks.as_slice().into(),
            needs: self.blocks.len(),
        });
        self.left = rung.left;
    }

    /// Which rung shows the stock at a playhead, when the first `held` of
    /// the ladder's blocks are with the graphics card: the last rung at or
    /// before the playhead that has every block it needs.
    pub fn shown(&self, at: f64, held: usize) -> Option<&Standing> {
        let ready = self.rungs.iter().take_while(|rung| rung.needs <= held);
        let rung = crate::play::rung(ready.map(|rung| rung.at), at)?;
        self.rungs.get(rung)
    }

    /// How many more of the ladder's blocks may be handed to the graphics
    /// card in one frame, when it holds the first `held`: as many as come
    /// to `most` bytes, and one at the least.
    pub fn admit(&self, held: usize, most: usize) -> usize {
        let mut sum = 0;
        let waiting = self.blocks.iter().skip(held);
        let within = waiting.take_while(|block| {
            let fits = sum == 0 || sum + bytes(block) <= most;
            sum += bytes(block);
            fits
        });
        within.count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::play::tests::run;

    fn block(vertices: usize) -> Arc<Shape> {
        Arc::new(Shape {
            lines: false,
            vertices: vec![[0.0; 6]; vertices],
            indices: vec![0; 2 * vertices],
        })
    }

    fn rung(of: &Arc<Played>, at: f64, new: &[usize], blocks: &[u32], left: usize) -> Made {
        Made {
            of: of.clone(),
            rung: Ok(Rung {
                at,
                new: new.iter().map(|vertices| block(*vertices)).collect(),
                blocks: blocks.to_vec(),
                left,
            }),
        }
    }

    #[test]
    fn a_ladder_shows_the_last_rung_at_or_before_the_playhead_that_is_whole() {
        let run = run();
        let mut ladder = Ladder::of(run.clone());
        assert_eq!(
            (ladder.left, ladder.shown(3.0, 0)),
            (ladder.of.rungs(RUNGS).len(), None)
        );

        ladder.take(&rung(&run, 1.0, &[10, 10], &[0, 1], 2));
        ladder.take(&rung(&run, 2.5, &[10], &[0, 2], 1));
        ladder.take(&rung(&run, 4.0, &[10, 10], &[3, 4], 0));
        assert_eq!((ladder.left, ladder.blocks.len()), (0, 5));
        let steps = |at: f64, held: usize| ladder.shown(at, held).map(|rung| rung.at);
        assert_eq!(steps(0.5, 5), None);
        assert_eq!(steps(1.0, 5), Some(1.0));
        assert_eq!(steps(2.4, 5), Some(1.0));
        assert_eq!(steps(3.9, 5), Some(2.5));
        assert_eq!(steps(4.0, 5), Some(4.0));
        assert_eq!(ladder.shown(3.0, 5).map(|r| &*r.blocks), Some(&[0, 2][..]));

        // A rung whose blocks the graphics card does not hold yet is not
        // shown, nor is any after it: the one before stands in.
        assert_eq!(steps(4.5, 4), Some(2.5));
        assert_eq!(steps(4.5, 2), Some(1.0));
        assert_eq!(steps(4.5, 1), None);

        // A rung of another run, one that does not rise, and one that
        // names a block nothing counts are not taken.
        let other = crate::play::tests::run();
        ladder.take(&rung(&other, 5.0, &[], &[0], 0));
        ladder.take(&rung(&run, 4.0, &[], &[0], 0));
        ladder.take(&rung(&run, 5.0, &[], &[9], 0));
        assert_eq!(ladder.rungs.len(), 3);

        // A run that could not be cut through has no more rungs to come,
        // and the ones made stand.
        let mut failing = Ladder::of(run.clone());
        failing.take(&rung(&run, 1.0, &[10], &[0], 5));
        assert_eq!((failing.left, failing.failed.is_some()), (5, false));
        failing.take(&Made {
            of: run.clone(),
            rung: Err(Unmade::Stock(StockError::CellSize)),
        });
        assert_eq!((failing.left, failing.failed.is_some()), (0, true));
        assert_eq!(failing.shown(2.0, 1).map(|rung| rung.at), Some(1.0));
    }

    #[test]
    fn a_ladder_let_go_is_made_no_further() {
        let ladder = Ladder::of(run());
        let job = ladder.job();
        assert!(!job.dropped.load(Ordering::Relaxed));
        drop(ladder);
        assert!(job.dropped.load(Ordering::Relaxed));
    }

    #[test]
    fn blocks_are_handed_over_a_few_at_a_time() {
        let run = run();
        let mut ladder = Ladder::of(run.clone());
        ladder.take(&rung(&run, 1.0, &[100, 10, 10, 10, 100], &[0], 0));
        let one = bytes(&block(10));
        assert_eq!(one, 10 * 24 + 20 * 4);
        // The first waiting is handed over however large, and then as
        // many as fit.
        assert_eq!(ladder.admit(0, 1), 1);
        assert_eq!(ladder.admit(0, 11 * one), 2);
        assert_eq!(ladder.admit(1, 2 * one), 2);
        assert_eq!(ladder.admit(1, 100 * one), 4);
        assert_eq!(ladder.admit(4, 1), 1);
        assert_eq!(ladder.admit(5, 1000), 0);
    }

    const TEXT: &str = "units mm
stock Box(w=40, l=30, h=10, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Low(origin=0 0 -4, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Low
    10 8
    30 8
    30 22
    10 22
)
surface Floor Region(loop=Rim)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=4.0, stepdown=5,
           direction=climb, entry=plunge, feed=800, plunge=300, lift=5, spindle=3000,
           coolant=on)
";

    #[test]
    #[ignore = "slow"]
    fn the_rungs_of_a_run_share_the_blocks_its_steps_did_not_reach() {
        let project = bedev_project::Project::read(TEXT).unwrap();
        let before = project.stock().unwrap();
        let planned = project.plan().unwrap();
        let played = Arc::new(Played::of(
            &planned[0].path,
            &project.tools[0].tool,
            &before,
            None,
        ));
        let mut ladder = Ladder::of(played.clone());
        let expected = ladder.left;
        make(&played, 8, &mut |rung| {
            ladder.take(&Made {
                of: played.clone(),
                rung: Ok(rung),
            });
            true
        })
        .unwrap();
        assert!(expected > 8, "the ladder counts its rungs at their most");
        assert_eq!((ladder.rungs.len(), ladder.left), (8, 0));

        // Every rung is a whole surface, and each after the first has
        // blocks of the rung before it.
        let whole = planned[0].after.surface().tris.len();
        let triangles = |rung: &Standing| -> usize {
            let blocks = rung.blocks.iter();
            blocks
                .map(|b| ladder.blocks[*b as usize].indices.len() / 3)
                .sum()
        };
        for pair in ladder.rungs.windows(2) {
            let shared = pair[1].blocks.iter().filter(|b| pair[0].blocks.contains(b));
            assert!(shared.count() > 0);
            assert!(pair[0].at < pair[1].at && pair[0].needs <= pair[1].needs);
        }
        for rung in &ladder.rungs {
            let count = triangles(rung);
            assert!(count > whole / 2 && count < whole * 2, "{count} {whole}");
        }
        // Held as shared blocks, the ladder is less than its rungs each
        // held whole.
        let held: usize = ladder.blocks.iter().map(|b| bytes(b)).sum();
        let apart: usize = ladder.rungs.iter().map(|r| triangles(r) * 12).sum();
        assert!(held < apart, "{held} {apart}");

        // Making stops when it is told to.
        let mut made = 0;
        make(&played, 8, &mut |_| {
            made += 1;
            made < 2
        })
        .unwrap();
        assert_eq!(made, 2);
    }

    #[test]
    fn a_ladder_whose_making_panics_has_no_more_rungs_and_the_next_is_made() {
        fn make(_: &Played, _: usize, _: &mut dyn FnMut(Rung) -> bool) -> Result<(), StockError> {
            panic!("the ladder went wrong")
        }
        let (send, got) = mpsc::channel();
        let maker = Maker::spawn_making(make, move |made| send.send(made).is_ok());
        let wait = std::time::Duration::from_secs(5);
        for _ in 0..2 {
            let mut ladder = Ladder::of(run());
            maker.send(ladder.job());
            let made = got.recv_timeout(wait).unwrap();
            ladder.take(&made);
            assert_eq!(ladder.left, 0);
            let Some(Unmade::Panicked(why)) = &ladder.failed else {
                panic!("{:?}", ladder.failed);
            };
            assert!(why.to_string().contains("the ladder went wrong"), "{why}");
        }
    }
}
