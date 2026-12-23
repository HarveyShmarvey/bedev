use super::*;
use crate::tests::{endmill, leaning, round_blank, HOW};
use crate::{
    pocket_entered, pocket_trimmed, side_passes, side_worn, Cutting, Direction, Entry, Pass, Siding,
};
use bedev_math::V3;
use bedev_path::{SetupId, ToolId};
use bedev_surface::{Extrude, Region, ToolSide};

const TOLERANCE: f64 = 0.01;
const FAST: f64 = 3000.0;

/// The plunge feed begun 1.5 above material, with no feed for the ways
/// through air and with one.
const STYLES: [Approach; 2] = [
    Approach {
        feed_height: 1.5,
        fast_feed: None,
    },
    Approach {
        feed_height: 1.5,
        fast_feed: Some(FAST),
    },
];

const LEVELS: Cutting = Cutting {
    stepdown: 2.0,
    ..HOW
};

fn ids() -> (SetupId, ToolId) {
    (SetupId(0), ToolId(1))
}

fn rectangle(half: [f64; 2]) -> Vec<[f64; 2]> {
    let [x, y] = half;
    vec![[-x, -y], [x, -y], [x, y], [-x, y]]
}

/// A 24 by 16 floor 4 under the top of a round blank, on a leaning
/// frame.
fn floor() -> (Region, Stock) {
    let (origin, u, v) = leaning();
    let flat = Region::new(origin, u, v, rectangle([12.0, 8.0])).expect("flat");
    let stock = round_blank(&flat, 30.0, 8.0, 4.0);
    (flat, stock)
}

fn pocketed(entry: Entry) -> (Path, Stock) {
    let (flat, stock) = floor();
    let (setup, id) = ids();
    let path = pocket_entered(
        &flat,
        &endmill(6.0),
        &stock,
        &LEVELS,
        Direction::Climb,
        Some(0.01),
        entry,
        setup,
        id,
    );
    (path.expect("path"), stock)
}

/// A pass at each of two levels round a boss that stands in the blank.
fn boss() -> (Extrude, Stock, Pass) {
    let (flat, stock) = floor();
    let (origin, u, v) = leaning();
    let walls = Extrude::new(
        origin,
        u,
        v,
        rectangle([12.0, 8.0]),
        0.0,
        4.0,
        ToolSide::Outside,
    )
    .expect("walls");
    assert_eq!(walls.axis(), flat.axis());
    let how = Pass {
        feed: 800.0,
        plunge: 300.0,
        lift: 5.0,
        stepdown: 2.0,
        leave: None,
    };
    (walls, stock, how)
}

/// What must be so of a path and of it with its ways down and lifts made
/// as `how` says. Every step the path had is there, at its pose and in
/// its order, and moves as it did but for a lift. A pose put in is on the
/// way down it divides, with its axis, and what is put in meets nothing:
/// from it the stated height is left before material, or before the pose
/// the way ends at, to twice the tolerance. What stands is what stood.
/// Gives how many ways down were divided and how many lifts are fed.
fn proved(stock: &Stock, tool: &Tool, whole: &Path, made: &Path, how: &Approach) -> (usize, usize) {
    let sil = Silhouette::of(tool);
    let met = stock.met_by(&sil, made, TOLERANCE).expect("met");
    let mut own = whole.steps.iter().enumerate();
    let mut next = own.next();
    let (mut divided, mut lifted) = (0, 0);
    for (j, step) in made.steps.iter().enumerate() {
        let (i, was) = next.expect("no step is past the path's last");
        if was.pose == step.pose {
            if was.motion != step.motion {
                assert!(is_lift(&whole.steps, i), "step {i}");
                assert!(
                    matches!(step.motion, Motion::Cut { feed, .. } if Some(feed) == how.fast_feed)
                );
                assert!(!met[j], "lift {j} meets material");
                lifted += 1;
            }
            next = own.next();
            continue;
        }
        divided += 1;
        assert!(is_down(&whole.steps, i), "step {i}");
        let from = whole.steps[i - 1].pose;
        let (gone, left) = (step.pose.tip - from.tip, was.pose.tip - step.pose.tip);
        let axis = from.axis;
        assert_eq!(step.pose.axis, axis);
        assert!(gone.dot(axis) < 0.0 && gone.cross(axis).length() < 1e-9);
        assert!(left.dot(axis) < 0.0 && left.cross(axis).length() < 1e-9);
        match (step.motion, how.fast_feed) {
            (Motion::Reposition, None) => {}
            (Motion::Cut { feed, .. }, Some(fast)) => assert_eq!(feed, fast),
            other => panic!("{other:?}"),
        }
        assert!(!met[j], "way {j} meets material");
        // From there on at the plunge feed: as far as stated in air.
        let clear = stock
            .clear_along(&sil, made, &[j + 1], TOLERANCE)
            .expect("clear")[0];
        let air = clear.min(left.length());
        assert!(
            air > how.feed_height - 1e-6 && air < how.feed_height + 2.0 * TOLERANCE + 1e-6,
            "{air}"
        );
    }
    assert!(next.is_none(), "every step is there");
    let (with, without) = (
        stock.cut(&sil, whole).expect("cut"),
        stock.cut(&sil, made).expect("cut"),
    );
    let mut seen = 0;
    with.rebuilt_since(stock, &mut |centre, _, held| {
        let other = without.value(centre);
        if held < 0.0 || other < 0.0 {
            seen += 1;
            assert!(f64::from((held - other).abs()) <= TOLERANCE, "{centre:?}");
        }
    });
    assert!(seen > 0);
    (divided, lifted)
}

fn made(stock: &Stock, tool: &Tool, path: &Path, how: &Approach) -> Path {
    approached(stock, tool, path.clone(), &[], how, TOLERANCE)
        .expect("made")
        .0
}

fn count(path: &Path, of: impl Fn(&[Step], usize) -> bool) -> usize {
    (0..path.steps.len())
        .filter(|&i| of(&path.steps, i))
        .count()
}

#[test]
fn the_plunge_feed_begins_the_stated_height_above_material_however_the_tool_enters() {
    let tool = endmill(6.0);
    let entries = [
        Entry::Plunge,
        Entry::Ramp { angle: 5.0 },
        Entry::Helix {
            angle: 5.0,
            diameter: 3.0,
        },
    ];
    for entry in entries {
        let (path, stock) = pocketed(entry);
        let axis = path.steps[0].pose.axis;
        assert!(axis.cross(V3::Z).length() > 0.3, "the frame really leans");
        let (downs, lifts) = (count(&path, is_down), count(&path, is_lift));
        assert!(downs >= 2 && lifts >= 2, "{entry:?}");
        for how in STYLES {
            let made = made(&stock, &tool, &path, &how);
            let (divided, lifted) = proved(&stock, &tool, &path, &made, &how);
            assert_eq!(divided, downs, "{entry:?}");
            let fed = if how.fast_feed.is_some() { lifts } else { 0 };
            assert_eq!(lifted, fed, "{entry:?}");
            // The moves over at the height travelled at do not cut.
            for i in 1..made.steps.len() {
                let (a, b) = (made.steps[i - 1], made.steps[i]);
                let travel = |s: Step| (s.pose.tip - path.steps[0].pose.tip).dot(axis).abs() < 1e-9;
                if travel(a) && travel(b) {
                    assert_eq!(b.motion, Motion::Reposition, "{i}");
                }
            }
        }
    }
}

#[test]
fn a_pass_round_walls_comes_down_and_lifts_so_at_each_level() {
    let tool = endmill(6.0);
    let (walls, stock, how) = boss();
    let (setup, id) = ids();
    for lead in [None, Some(4.0)] {
        let path = side_passes(
            &walls,
            &tool,
            &stock,
            &how,
            &Siding::ONCE,
            Some(0.01),
            lead,
            Direction::Climb,
            setup,
            id,
        )
        .expect("path");
        for style in STYLES {
            let made = made(&stock, &tool, &path, &style);
            let fed = if style.fast_feed.is_some() { 2 } else { 0 };
            assert_eq!(proved(&stock, &tool, &path, &made, &style), (2, fed));
        }
    }
}

#[test]
fn the_shift_of_wear_compensation_comes_on_and_goes_off_during_the_moves_it_did() {
    let tool = endmill(6.0);
    let (walls, stock, how) = boss();
    let (setup, id) = ids();
    let (path, worn) = side_worn(
        &walls,
        &tool,
        &stock,
        &how,
        &Siding::ONCE,
        Some(0.01),
        Some(4.0),
        Direction::Climb,
        setup,
        id,
    )
    .expect("worn");
    assert_eq!(worn.len(), 2);
    for style in STYLES {
        let (made, said) =
            approached(&stock, &tool, path.clone(), &worn, &style, TOLERANCE).expect("made");
        proved(&stock, &tool, &path, &made, &style);
        assert_eq!(said.len(), worn.len());
        for (is, was) in said.iter().zip(&worn) {
            assert_eq!(is.side, was.side);
            // The same steps, from the one before it comes on to the one
            // it goes off during.
            assert_eq!(
                made.steps[is.on - 1..=is.off],
                path.steps[was.on - 1..=was.off]
            );
        }
        assert!(said[1].on > worn[1].on);
    }
}

#[test]
fn a_height_no_less_than_the_way_down_leaves_it_as_it_was() {
    let tool = endmill(6.0);
    let (path, stock) = pocketed(Entry::Plunge);
    // The tool travels 5 above the blank's top.
    let how = |feed_height: f64, fast_feed| Approach {
        feed_height,
        fast_feed,
    };
    assert_eq!(made(&stock, &tool, &path, &how(9.5, None)), path);
    // The lifts are fed all the same.
    let fed = how(9.5, Some(FAST));
    let lifted = made(&stock, &tool, &path, &fed);
    assert_eq!(
        proved(&stock, &tool, &path, &lifted, &fed),
        (0, count(&path, is_lift))
    );
    // One less than a cell of the stock is taken for a cell.
    let least = made(&stock, &tool, &path, &how(1e-3, None));
    assert_eq!(least, made(&stock, &tool, &path, &how(stock.cell(), None)));
    proved(&stock, &tool, &path, &least, &how(stock.cell(), None));
}

#[test]
fn a_way_down_beside_what_the_holder_meets_is_fed_from_above_that() {
    // Down at each level beside a boss, which a holder wider than the
    // lead is long comes to stand over.
    let (walls, stock, how) = boss();
    let (setup, id) = ids();
    let mut held = endmill(6.0);
    held.flute_len = Some(2.5);
    held.stickout = Some(3.0);
    held.holder_nose_dia = Some(40.0);
    let path = side_passes(
        &walls,
        &held,
        &stock,
        &how,
        &Siding::ONCE,
        Some(0.01),
        None,
        Direction::Climb,
        setup,
        id,
    )
    .expect("path");
    let style = STYLES[1];
    let made = made(&stock, &held, &path, &style);
    // The blank's top is 4 up. At the first level the tool goes 2 under
    // it, and the holder's face stays above. At the second it goes 4
    // under, and the holder comes 1 into the blank: the lift from there
    // stays a move that does not cut, for checking to find.
    let (origin, axis) = (walls.at([0.0, 0.0], 0.0), walls.axis());
    let high = |step: &Step| (step.pose.tip - origin).dot(axis);
    let down: Vec<usize> = (1..made.steps.len())
        .filter(|&i| high(&made.steps[i]) < high(&made.steps[i - 1]) - 1e-9)
        .collect();
    assert_eq!(down.len(), 4);
    let starts = [high(&made.steps[down[0]]), high(&made.steps[down[2]])];
    assert!((starts[0] - 5.5).abs() < 1e-6, "{starts:?}");
    // Where the first level went is cut: under the tool nothing stands
    // above 2, and the holder meets the top with the tip at 1.
    assert!((starts[1] - 3.5).abs() < 1e-6, "{starts:?}");
    let lifts: Vec<Motion> = (1..made.steps.len())
        .filter(|&i| high(&made.steps[i]) > high(&made.steps[i - 1]) + 1e-9)
        .map(|i| made.steps[i].motion)
        .collect();
    assert_eq!(lifts.len(), 2);
    assert_ne!(lifts[0], Motion::Reposition);
    assert_eq!(lifts[1], Motion::Reposition);
}

#[test]
fn more_stretches_are_left_out_where_the_way_down_to_go_round_them_takes_less_time() {
    // A floor of which only the end is left to cut: long loops, most of
    // each in air.
    let (origin, u, v) = leaning();
    let floor = |from: f64| {
        let outline = vec![[from, -8.0], [30.0, -8.0], [30.0, 8.0], [from, 8.0]];
        Region::new(origin, u, v, outline).expect("flat")
    };
    let flat = floor(-30.0);
    let blank = round_blank(&flat, 60.0, 8.0, 4.0);
    let tool = endmill(6.0);
    let (setup, id) = ids();
    let slow = Cutting {
        plunge: 60.0,
        ..LEVELS
    };
    let first = pocket_entered(
        &floor(-6.0),
        &tool,
        &blank,
        &slow,
        Direction::Climb,
        None,
        Entry::Plunge,
        setup,
        id,
    )
    .expect("path");
    let stock = blank.cut(&Silhouette::of(&tool), &first).expect("cut");
    let quick = Rapid {
        rate: 60000.0,
        acceleration: Some(19613.3),
    };
    let trimmed = |how: Option<Approach>| {
        pocket_trimmed(
            &flat,
            &tool,
            &stock,
            &slow,
            Direction::Climb,
            None,
            Entry::Plunge,
            setup,
            id,
            TOLERANCE,
            Some(quick),
            how,
        )
        .expect("path")
    };
    // The time a path takes, each move without cutting from rest to
    // rest.
    let minutes = |path: &Path| -> f64 {
        let moves = path.steps.windows(2);
        moves
            .map(|pair| {
                let far = (pair[1].pose.tip - pair[0].pose.tip).length();
                match pair[1].motion {
                    Motion::Cut { feed, .. } => far / feed,
                    Motion::Reposition => quick.minutes(far),
                }
            })
            .sum()
    };
    let bare = trimmed(None);
    for how in STYLES {
        let less = trimmed(Some(how));
        assert!(
            count(&less, is_down) > count(&bare, is_down),
            "{how:?}: {} and {}",
            count(&less, is_down),
            count(&bare, is_down)
        );
        // What is judged with the ways as they will go is quicker once
        // they do go so.
        let (judged, not) = (
            made(&stock, &tool, &less, &how),
            made(&stock, &tool, &bare, &how),
        );
        proved(&stock, &tool, &less, &judged, &how);
        assert!(minutes(&judged) < minutes(&not), "{how:?}");
        assert!(minutes(&not) < minutes(&bare), "{how:?}");
    }
}

#[test]
fn a_height_or_a_feed_that_is_not_positive_is_refused() {
    let tool = endmill(6.0);
    let (path, stock) = pocketed(Entry::Plunge);
    let refused = |feed_height: f64, fast_feed: Option<f64>| {
        let how = Approach {
            feed_height,
            fast_feed,
        };
        approached(&stock, &tool, path.clone(), &[], &how, TOLERANCE).err()
    };
    for none in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(refused(none, None), Some(OpsError::FeedHeight));
        assert_eq!(refused(1.0, Some(none)), Some(OpsError::Feed));
    }
    assert_eq!(refused(1.0, Some(1.0)), None);
}

#[test]
fn a_path_the_stock_cannot_follow_is_given_as_it_is() {
    let tool = endmill(6.0);
    let (mut path, stock) = pocketed(Entry::Plunge);
    path.steps[1].pose.axis = V3::new(0.0, 0.0, 2.0);
    assert_eq!(made(&stock, &tool, &path, &STYLES[1]), path);
}
