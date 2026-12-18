//! Walls that say what bounds the space on the tool's side of them: a
//! pocket's with a boss left standing in it, and the boss's inside the
//! pocket. Read, planned and checked.

use super::*;
use bedev_surface::BoundError;

/// A pocket 32 by 24 and 5 deep, its corners rounded to 4, in the top of
/// a round blank 50 across that stands along an axis leaning 30 degrees,
/// with a round boss 10
/// across left standing in its middle, the boss's top edge chamfered 1
/// wide. An end mill clears the floor round the boss and leaves 0.3,
/// goes round the pocket's walls and the boss's, and takes what is left
/// on the floor, and a chamfer mill goes round the boss's top edge.
pub(super) const BOSSED: &str = "\
units mm
stock Cylinder(dia=50, h=10, base=0 5 -8.6602540378, axis=0 -1 1.7320508076)
tool T1 Endmill(dia=6.0)
tool T3 ChamferMill(angle=90.0, gauge_dia=8.0, gauge_z=3.75, dia=12.0, tip_dia=0.5)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 -1 1.7320508076, u=1 0 0)
frame Deep(origin=0 2.5 -4.3301270189, normal=0 -1 1.7320508076, u=1 0 0)
curve Pocket Loop(frame=Deck
    -12 -12
    12 -12
    arc 12 -8 ccw
    16 -8
    16 8
    arc 12 8 ccw
    12 12
    -12 12
    arc -12 8 ccw
    -16 8
    -16 -8
    arc -12 -8 ccw
)
curve Boss Circle(frame=Deck, centre=0 0, dia=10)
curve Rim Loop(frame=Deep
    -12 -12
    12 -12
    arc 12 -8 ccw
    16 -8
    16 8
    arc 12 8 ccw
    12 12
    -12 12
    arc -12 8 ccw
    -16 8
    -16 -8
    arc -12 -8 ccw
)
curve Foot Circle(frame=Deep, centre=0 0, dia=10)
curve Pin Circle(frame=Deck, centre=12 0, dia=2)
curve Far Circle(frame=Deck, centre=30 0, dia=2)
surface Floor Region(loop=Rim, less=Foot)
surface PocketWalls Extrude(loop=Pocket, less=Boss, low=-5, high=0, side=inside)
surface BossWalls Extrude(loop=Boss, within=Pocket, low=-5, high=0, side=outside, chamfer=1)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=2.4, stepdown=5, leave=0.3,
           chord=0.01, direction=climb, entry=plunge, feed=800, plunge=300, lift=5,
           spindle=3000, coolant=on)
run Side(setup=Top, tool=T1, walls=PocketWalls, stepdown=5, direction=climb,
         chord=0.01, feed=600, plunge=300, lift=5, spindle=3000, coolant=on)
run Side(setup=Top, tool=T1, walls=BossWalls, stepdown=5, direction=climb,
         chord=0.01, feed=600, plunge=300, lift=5, spindle=3000, coolant=on)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=2.4, stepdown=5,
           chord=0.01, direction=climb, entry=plunge, feed=600, plunge=300, lift=5,
           spindle=3000, coolant=on)
run Edge(setup=Top, tool=T3, walls=BossWalls, direction=climb, chord=0.01,
         feed=400, plunge=150, lift=5, spindle=6000, coolant=on)
";

/// The line a piece of the text stands on, from one.
fn line_of(text: &str, piece: &str) -> usize {
    let at = text.find(piece).expect(piece);
    text[..at].lines().count() + 1
}

/// What reading the text with one piece of it replaced says.
fn fault(from: &str, to: &str) -> Option<(usize, Fault)> {
    assert!(BOSSED.contains(from), "{from}");
    Project::read(&BOSSED.replacen(from, to, 1))
        .err()
        .map(|e| (e.line, e.fault))
}

/// Where a point drawn in the project's first frame is, this high above
/// it.
fn at(project: &Project, uv: [f64; 2], h: f64) -> P3 {
    let frame = &project.frames[0];
    frame.at(uv) + frame.normal * h
}

#[test]
fn walls_name_the_loops_that_bound_their_space() {
    let project = Project::read(BOSSED).expect("read");
    let curve = |name: &str| {
        project
            .curves
            .iter()
            .position(|c| c.name == name)
            .expect("a curve")
    };
    let (floor, around, stands) = (
        &project.surfaces[0],
        &project.surfaces[1],
        &project.surfaces[2],
    );
    assert_eq!(
        (floor.less.clone(), floor.within),
        (vec![curve("Foot")], None)
    );
    assert_eq!(
        (around.less.clone(), around.within),
        (vec![curve("Boss")], None)
    );
    assert_eq!(
        (stands.less.clone(), stands.within),
        (vec![], Some(curve("Pocket")))
    );
    let walls = around.extrude().expect("walls");
    assert_eq!((walls.less().len(), walls.within()), (1, None));
    assert_eq!(walls.tool_side(), ToolSide::Inside);
    let walls = stands.extrude().expect("walls");
    assert!(walls.less().is_empty() && walls.within().is_some());
    assert!(walls.broken().is_some(), "bounds and a break go together");
    // The walls a run follows are still the one loop's: eight sides
    // inside, and a circle outside.
    assert_eq!(around.extrude().map(|w| w.outline().len()), Some(8));
    assert_eq!(walls.outline().len(), 1);
    // Two things standing in one pocket: each is left out of the
    // other's space.
    let two = BOSSED
        .replace("less=Boss,", "less=Boss Pin,")
        .replace("within=Pocket,", "within=Pocket, less=Pin,");
    let two = Project::read(&two).expect("read");
    assert_eq!(two.surfaces[1].less, vec![curve("Boss"), curve("Pin")]);
    assert_eq!(two.surfaces[2].less, vec![curve("Pin")]);
    assert_eq!(two.surfaces[2].within, Some(curve("Pocket")));
    // The bounding loops are part of what a statement says.
    let said = &project.statements[project.statement(Line::Surface, 2).expect("a statement")];
    let field = |name: &str| said.fields.iter().find(|f| f.name == name);
    assert_eq!(
        field("within").map(|f| f.value.text.as_str()),
        Some("Pocket")
    );
    assert!(field("less").is_none());
}

#[test]
fn the_finished_part_keeps_the_boss_and_the_surround_and_loses_what_is_between() {
    let project = Project::read(BOSSED).expect("read");
    assert!(project.frames[0].normal.z < 0.9, "the frame leans");
    let near = |got: f64, want: f64| assert!((got - want).abs() < 1e-8, "{got} is not {want}");
    let d = |uv, h| project.finished(at(&project, uv, h));
    // In the boss, which is kept: its top is nearest, then its wall.
    near(d([0.0, 0.0], -2.5), -2.5);
    near(d([3.5, 0.0], -3.0), -1.5);
    // Between the boss and the pocket's wall, which is taken: the boss's
    // wall, the floor and the pocket's wall.
    near(d([7.0, 0.0], -3.0), 2.0);
    near(d([9.0, 0.0], -4.0), 1.0);
    near(d([15.0, 0.0], -2.0), 1.0);
    near(d([0.0, -11.5], -2.0), 0.5);
    // Outside the pocket, which is kept.
    near(d([19.0, 0.0], -4.0), -3.0);
    near(d([0.0, 14.0], -4.0), -2.0);
    // Over the pocket is air, as far from the part as the boss's side,
    // over the surround the top is nearest, and under the walls' low
    // end the part is whole.
    near(d([9.0, 0.0], 1.0), 4.0);
    near(d([19.0, 0.0], 1.0), 1.0);
    near(d([9.0, 0.0], -7.0), -2.0);
    // Under the boss the blank's far end is nearest.
    near(d([0.0, 0.0], -7.0), -3.0);
    // On the boss's chamfer, and under it.
    near(d([4.5, 0.0], -0.5), 0.0);
    near(d([4.0, 0.0], -1.0), -(0.5f64.sqrt()));
    // The pocket's own top edge is sharp.
    near(d([16.5, 0.0], -0.1), -0.1);
    // It changes by no more than the way gone.
    let mut before: Option<(P3, f64)> = None;
    for i in 0..50 {
        for j in 0..36 {
            for k in 0..12 {
                let uv = [-24.0 + 0.97 * i as f64, -17.0 + 0.97 * j as f64];
                let p = at(&project, uv, -8.0 + 0.9 * k as f64);
                let here = project.finished(p);
                if let Some((q, there)) = before {
                    assert!((here - there).abs() <= (p - q).length() + 1e-9);
                }
                before = Some((p, here));
            }
        }
    }
}

#[test]
fn the_part_is_the_same_whichever_walls_say_the_space_and_in_either_order() {
    let whole = Project::read(BOSSED).expect("read");
    let lines: Vec<&str> = BOSSED.lines().collect();
    let (a, b) = (
        line_of(BOSSED, "surface PocketWalls") - 1,
        line_of(BOSSED, "surface BossWalls") - 1,
    );
    // The two statements the other way round.
    let mut swapped = lines.clone();
    swapped.swap(a, b);
    let swapped = Project::read(&swapped.join("\n")).expect("read");
    // The space said once, by either of the two, with no break: and
    // without the runs, which each need both.
    let sharp: Vec<&str> = BOSSED
        .lines()
        .take_while(|l| !l.starts_with("run "))
        .collect();
    let only = |keep: usize, drop: usize| {
        let mut text = sharp.clone();
        let kept = text[keep].replace(", chamfer=1", "");
        text[keep] = &kept;
        text.remove(drop);
        Project::read(&text.join("\n")).expect("read")
    };
    let (pocket, boss) = (only(a, b), only(b, a));
    let both = {
        let mut text = sharp.clone();
        let kept = text[b].replace(", chamfer=1", "");
        text[b] = &kept;
        Project::read(&text.join("\n")).expect("read")
    };
    for i in 0..50 {
        for j in 0..36 {
            for k in 0..12 {
                let uv = [-24.0 + 0.97 * i as f64, -17.0 + 0.97 * j as f64];
                let p = at(&whole, uv, -8.0 + 0.9 * k as f64);
                assert_eq!(whole.finished(p), swapped.finished(p));
                let once = pocket.finished(p);
                assert_eq!(once, boss.finished(p));
                assert_eq!(once, both.finished(p));
                // A break takes from the part and gives nothing back.
                assert!(whole.finished(p) >= once);
            }
        }
    }
}

#[test]
fn the_runs_keep_the_tool_between_the_walls_and_leave_nothing_standing() {
    let project = Project::read(BOSSED).expect("read");
    let planned = project.plan().expect("planned");
    let normal = project.frames[0].normal;
    let pocket = project.curves[0].outline().expect("a loop");
    let boss = project.curves[1].outline().expect("a circle");
    let walls = project.surfaces[1].extrude().expect("walls");
    // Round the pocket's walls and round the boss's, the tool's centre
    // is never nearer either loop than its radius.
    for cut in &planned[1..3] {
        let steps = &cut.path.steps;
        assert!(steps.iter().all(|s| s.pose.axis == normal));
        for pair in steps.windows(2) {
            for i in 0..=8 {
                let t = f64::from(i) / 8.0;
                let p = pair[0].pose.tip + (pair[1].pose.tip - pair[0].pose.tip) * t;
                let (uv, _) = walls.locate(p);
                assert!(pocket.depth(uv) >= 3.0 - 1e-9, "{uv:?}");
                assert!(-boss.depth(uv) >= 3.0 - 1e-9, "{uv:?}");
            }
        }
    }
    // The chamfer mill's axis keeps the tool's width at the top from the
    // pocket: 1 more than it is set off the boss.
    let off = |s: &bedev_path::Step| -boss.depth(walls.locate(s.pose.tip).0);
    let set = planned[4]
        .path
        .steps
        .iter()
        .map(off)
        .fold(f64::MAX, f64::min);
    for s in &planned[4].path.steps {
        let (uv, _) = walls.locate(s.pose.tip);
        assert!(pocket.depth(uv) >= set + 1.0 - 0.02, "{uv:?}");
    }
    let found = project.check(&planned, 0.01).expect("checked");
    assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
    // The boss stands and the floor round it is bare.
    let after = &planned[4].after;
    assert!(after.material_at(at(&project, [0.0, 0.0], -2.5)));
    assert!(after.material_at(at(&project, [19.0, 0.0], -2.5)));
    assert!(!after.material_at(at(&project, [9.0, 0.0], -4.9)));
    assert!(!after.material_at(at(&project, [-14.0, 10.0], -4.9)));
    assert!(after.material_at(at(&project, [9.0, 0.0], -5.1)));
    // What the first run left on the walls stands until each is cut.
    let (on_wall, on_boss) = (
        at(&project, [0.0, -11.85], -2.5),
        at(&project, [5.15, 0.0], -2.5),
    );
    let stands = |run: usize, p: P3| planned[run].after.material_at(p);
    assert!(stands(0, on_wall) && stands(0, on_boss));
    assert!(!stands(1, on_wall) && stands(1, on_boss));
    assert!(!stands(2, on_wall) && !stands(2, on_boss));
}

#[test]
fn a_gap_narrower_than_the_tool_is_refused_on_the_runs_line_by_name() {
    let refused = |text: &str| {
        let project = Project::read(text).expect("read");
        let e = project.plan().expect_err("refused");
        (e.line, e.why.clone(), e.to_string())
    };
    // A boss 14 across leaves 5 beside it, and the tool is 6. The
    // pocket's floor is cleared where the tool can go: its walls are
    // what cannot be cut.
    let wide = BOSSED.replace("dia=10)", "dia=14)");
    let (line, why, said) = refused(&wide);
    assert_eq!(
        line,
        line_of(&wide, "run Side(setup=Top, tool=T1, walls=PocketWalls")
    );
    let Why::Gap {
        walls,
        bound,
        at: place,
        gap,
        needs,
    } = why
    else {
        panic!("{said}");
    };
    assert_eq!((walls.as_str(), bound.as_str()), ("PocketWalls", "Boss"));
    assert!((gap - 5.0).abs() < 1e-6 && (needs - 6.0).abs() < 1e-6);
    let project = Project::read(&wide).expect("read");
    let frame = &project.frames[0];
    let from = place - frame.origin;
    let (u, v, h) = (
        from.dot(frame.u),
        from.dot(frame.v()),
        from.dot(frame.normal),
    );
    assert!(u.abs() < 1e-3 && (v.abs() - 9.0).abs() < 1e-6, "{u} {v}");
    assert!(h.abs() < 1e-9, "at the walls' high end");
    assert!(
        said.starts_with(&format!(
            "line {line}: the gap between `PocketWalls` and `Boss` is 5.000 mm at ("
        )) && said.ends_with("), and the tool needs 6.000 mm"),
        "{said}"
    );
    // Without that run the boss's walls are refused for the pocket.
    let lines: Vec<&str> = wide.lines().collect();
    let cut = line_of(&wide, "run Side(setup=Top, tool=T1, walls=PocketWalls") - 1;
    let without = [&lines[..cut], &lines[cut + 2..]].concat().join("\n");
    let (line, why, said) = refused(&without);
    assert_eq!(
        line,
        line_of(&without, "run Side(setup=Top, tool=T1, walls=BossWalls")
    );
    assert!(
        matches!(&why, Why::Gap { walls, bound, .. } if walls == "BossWalls" && bound == "Pocket"),
        "{said}"
    );
    // A lead that reaches the pocket's walls from the boss is refused
    // the same way: the pass starts 3 off the boss, 8 from the walls.
    let led = |lead: &str| {
        BOSSED.replace(
            "walls=BossWalls, stepdown=5,",
            &format!("walls=BossWalls, lead={lead}, stepdown=5,"),
        )
    };
    let (line, why, said) = refused(&led("10"));
    assert_eq!(
        line,
        line_of(BOSSED, "run Side(setup=Top, tool=T1, walls=BossWalls")
    );
    assert!(
        matches!(&why, Why::Gap { bound, .. } if bound == "Pocket"),
        "{said}"
    );
    assert!(Project::read(&led("4")).expect("read").plan().is_ok());
    // A chamfer mill too wide at every setting for a gap of 2, round a
    // boss 20 across.
    let from = line_of(BOSSED, "run Pocket(") - 1;
    let to = line_of(BOSSED, "run Edge(") - 1;
    let lines: Vec<&str> = BOSSED.lines().collect();
    let narrow = [&lines[..from], &lines[to..]]
        .concat()
        .join("\n")
        .replace("dia=10)", "dia=20)");
    let (line, why, said) = refused(&narrow);
    assert_eq!(line, line_of(&narrow, "run Edge("));
    assert!(
        matches!(&why, Why::Gap { walls, bound, gap, needs, .. }
            if walls == "BossWalls" && bound == "Pocket"
                && (gap - 2.0).abs() < 0.01 && (needs - 2.6875).abs() < 0.02),
        "{said}"
    );
}

#[test]
fn a_loop_that_cannot_bound_walls_is_refused_by_name_with_its_line() {
    let around = line_of(BOSSED, "surface PocketWalls");
    let stands = line_of(BOSSED, "surface BossWalls");
    let bound = |name: &str, why: Bounded| Fault::Bound {
        name: name.to_string(),
        why,
    };
    // Drawn in another frame.
    assert_eq!(
        fault("less=Boss,", "less=Foot,"),
        Some((around, bound("Foot", Bounded::OtherFrame)))
    );
    assert_eq!(
        fault("within=Pocket,", "within=Rim,"),
        Some((stands, bound("Rim", Bounded::OtherFrame)))
    );
    // Not inside the walls' loop, across it, or the loop itself.
    assert_eq!(
        fault("less=Boss,", "less=Far,"),
        Some((around, bound("Far", Bounded::Apart)))
    );
    assert_eq!(
        fault("centre=30 0, dia=2", "centre=16 0, dia=2"),
        None,
        "a curve nothing names bounds nothing"
    );
    let crossing = BOSSED
        .replace("centre=30 0, dia=2", "centre=16 0, dia=2")
        .replace("less=Boss,", "less=Far,");
    let e = Project::read(&crossing).expect_err("refused");
    assert_eq!((e.line, e.fault), (around, bound("Far", Bounded::Crosses)));
    assert_eq!(
        fault("less=Boss,", "less=Pocket,"),
        Some((around, bound("Pocket", Bounded::Crosses)))
    );
    // Two that overlap, and one named twice.
    let e = Project::read(
        &BOSSED
            .replace("centre=12 0, dia=2", "centre=5 0, dia=2")
            .replace("less=Boss,", "less=Boss Pin,"),
    )
    .expect_err("refused");
    assert_eq!(
        (e.line, e.fault),
        (around, bound("Pin", Bounded::Meets("Boss".to_string())))
    );
    assert_eq!(
        fault("less=Boss,", "less=Boss Boss,"),
        Some((around, Fault::Twice("Boss".to_string())))
    );
    assert_eq!(
        fault("less=Boss,", "less=,"),
        Some((around, Fault::Value("less")))
    );
    assert_eq!(
        fault("less=Boss,", "less=Nobody,"),
        Some((
            around,
            Fault::NoSuch {
                what: "curve",
                name: "Nobody".to_string()
            }
        ))
    );
    // A loop the walls are not inside, or cross.
    assert_eq!(
        fault("within=Pocket,", "within=Pin,"),
        Some((stands, bound("Pin", Bounded::Holds)))
    );
    assert_eq!(
        fault("within=Pocket,", "within=Boss,"),
        Some((stands, bound("Boss", Bounded::Crosses)))
    );
    assert_eq!(
        fault("within=Pocket,", "within=Nobody,"),
        Some((
            stands,
            Fault::NoSuch {
                what: "curve",
                name: "Nobody".to_string()
            }
        ))
    );
    // Beside walls with the tool outside: a loop outside the one they
    // stand in, and one inside their own.
    assert_eq!(
        fault("within=Pocket,", "within=Pocket, less=Far,"),
        Some((stands, bound("Far", Bounded::Leaves("Pocket".to_string()))))
    );
    let inner = BOSSED
        .replace("centre=12 0, dia=2", "centre=1 0, dia=2")
        .replace("within=Pocket,", "within=Pocket, less=Pin,");
    let e = Project::read(&inner).expect_err("refused");
    assert_eq!((e.line, e.fault), (stands, bound("Pin", Bounded::Apart)));
    // `within` with the tool inside, and `less` with the tool outside
    // and no `within`.
    assert_eq!(
        fault("less=Boss,", "within=Boss,"),
        Some((around, Fault::WithinInside))
    );
    assert_eq!(
        fault("within=Pocket,", "less=Pin,"),
        Some((stands, Fault::LessUnbounded))
    );
    // A drilled hole has nothing standing in it.
    let drilled =
        "surface BossWalls Extrude(loop=Boss, low=-5, high=0, side=inside, point=118, less=Pin)";
    let from = BOSSED.lines().nth(stands - 1).expect("the line");
    let text: String = BOSSED
        .replace(from, drilled)
        .lines()
        .take_while(|l| !l.starts_with("run "))
        .collect::<Vec<_>>()
        .join("\n");
    let e = Project::read(&text).expect_err("refused");
    assert_eq!((e.line, e.fault), (stands, Fault::PointedLess));
    // Each says which curve and why, where it stands.
    let said = |from: &str, to: &str| {
        Project::read(&BOSSED.replacen(from, to, 1))
            .expect_err("refused")
            .to_string()
    };
    assert_eq!(
        said("less=Boss,", "less=Far,"),
        format!("line {around}: `Far` is left out of the space beside walls, and is not on the side of them the tool is on")
    );
    assert_eq!(
        said("within=Pocket,", "within=Pin,"),
        format!("line {stands}: the walls stand within `Pin`, and their loop is not inside it")
    );
    assert_eq!(
        said("less=Boss,", "within=Boss,"),
        format!("line {around}: `within` is the loop walls stand inside, and goes with walls whose `side` is `outside`")
    );
    // A field on a line of its own is refused on that line.
    let tall = BOSSED.replace(
        "surface PocketWalls Extrude(loop=Pocket, less=Boss,",
        "surface PocketWalls Extrude(loop=Pocket,\n    less=Far,",
    );
    let e = Project::read(&tall).expect_err("refused");
    assert_eq!(
        (e.line, e.fault),
        (around + 1, bound("Far", Bounded::Apart))
    );
    // What the surface crate refuses is said as it says it.
    assert_eq!(
        Bounded::Loop(BoundError::NoArea),
        Bounded::Loop(BoundError::NoArea)
    );
}

#[test]
fn a_bound_that_changes_keeps_only_the_runs_before_its_walls_and_no_findings() {
    let old = Project::read(BOSSED).expect("read");
    assert_eq!((kept_runs(&old, &old), kept_findings(&old, &old)), (5, 5));
    // The pocket's walls with one more thing standing in them: the run
    // that clears the floor is what it was, and nothing after it.
    let more = Project::read(&BOSSED.replace("less=Boss,", "less=Boss Pin,")).expect("read");
    assert_eq!((kept_runs(&old, &more), kept_findings(&old, &more)), (1, 0));
    // The boss's walls with the pin beside them.
    let beside = BOSSED.replace("within=Pocket,", "within=Pocket, less=Pin,");
    let beside = Project::read(&beside).expect("read");
    assert_eq!(
        (kept_runs(&old, &beside), kept_findings(&old, &beside)),
        (2, 0)
    );
    // A bounding loop that moves is a change to the walls it bounds.
    let moved = Project::read(&BOSSED.replace(
        "centre=0 0, dia=10)\ncurve Rim",
        "centre=1 0, dia=10)\ncurve Rim",
    ))
    .expect("read");
    assert_eq!(
        (kept_runs(&old, &moved), kept_findings(&old, &moved)),
        (1, 0)
    );
}

#[test]
#[ignore = "slow"]
fn once_every_run_is_cut_nothing_is_left_standing_between_the_boss_and_the_walls() {
    let project = Project::read(BOSSED).expect("read");
    let planned = project.plan().expect("planned");
    let checks = Checks {
        engagement: false,
        ..Checks::ALL
    };
    let report = project.report(&planned, checks, 0.01).expect("checked");
    for run in &report.runs {
        assert_eq!(run.findings.as_deref(), Some(&[][..]));
        assert!(run.body.as_ref().expect("the body").touches.is_empty());
    }
    assert_eq!(report.leftover.expect("the leftover").cells, 0);
}
