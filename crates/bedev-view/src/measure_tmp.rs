//! temporary
#[test]
#[ignore = "slow"]
fn measure_ladders() {
    use crate::ladder::*;
    use crate::play::Played;
    use std::sync::Arc;
    use std::time::Instant;
    for case in ["pocket_levels", "chamfer_profile", "profile_boss", "tilted_face"] {
        let text = std::fs::read_to_string(format!("../bedev-oracle/cases/{case}.part")).unwrap();
        let project = bedev_project::Project::read(&text).unwrap();
        let blank = project.stock().unwrap();
        let t = Instant::now();
        let planned = project.plan().unwrap();
        println!("{case}: plan {:?}", t.elapsed());
        let mut before = blank.clone();
        for (run, planned) in project.runs.iter().zip(&planned) {
            let played = Arc::new(Played::of(&planned.path, &project.tools[run.tool].tool, &before));
            let t = Instant::now();
            let whole = planned.after.surface();
            let whole_bytes = whole.verts.len() * 24 + whole.tris.len() * 12;
            println!("  steps {} seconds {:.1} whole mesh {} bytes in {:?}", planned.path.steps.len(), played.whole(), whole_bytes, t.elapsed());
            for most in [64, 128] {
                let t = Instant::now();
                let mut ladder = Ladder::of(played.clone());
                let mut last = Instant::now();
                let mut longest = std::time::Duration::ZERO;
                let mut first = None;
                make(&played, most, &mut |rung| {
                    let took = last.elapsed();
                    if first.is_none() { first = Some(took); }
                    longest = longest.max(took);
                    last = Instant::now();
                    ladder.take(&Made { of: played.clone(), rung: Ok(rung) });
                    true
                }).unwrap();
                let held: usize = ladder.blocks.iter().map(|b| bytes(b)).sum();
                let most_blocks = ladder.rungs.iter().map(|r| r.blocks.len()).max().unwrap_or(0);
                println!("  most {most}: rungs {} in {:?} (first {:?}, longest {:?}), blocks {} bytes {} ({:.1} MB), blocks a rung {}", ladder.rungs.len(), t.elapsed(), first, longest, ladder.blocks.len(), held, held as f64 / 1048576.0, most_blocks);
            }
            before = planned.after.clone();
        }
    }
}
