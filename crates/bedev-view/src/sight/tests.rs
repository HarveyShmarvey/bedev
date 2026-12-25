use std::sync::Arc;

use super::*;
use crate::report::Mark;
use crate::tests::{opened, plate, playable};
use crate::views::{Act, Preset};
use crate::{play, Message, Show};

const SIZES: [Size; 3] = [
    Size::new(900.0, 600.0),
    Size::new(500.0, 900.0),
    Size::new(700.0, 700.0),
];

/// A window on a plate 80 by 60 by 12 with holes in it, its top at nothing, whose part is as
/// large as its blank and is held turned by `held`.
fn window(held: Matrix) -> Window {
    let mut part = Arc::into_inner(plate(|text| text)).expect("nothing else holds it");
    part.centre = [40.0, 30.0, -6.0];
    part.reach = 50.4;
    part.hold = 60.0;
    for stage in &mut part.stages {
        stage.held = held;
    }
    opened(Show::Part(Arc::new(part)))
}

fn mark(window: &mut Window, at: P3) {
    window.update(Message::Mark(Mark::place(at)));
    window.work();
}

/// Where a place is in the picture from an eye, from its middle, as a
/// share of half its height and width.
fn pictured(window: &Window, aim: Aim, at: P3) -> [f32; 2] {
    let part = window.part().unwrap();
    let wide = window.looking.sight.width / window.looking.sight.height;
    let eye = aim.eye(part.centre, part.reach, part.hold, wide, window.standing());
    let at = [at.x as f32, at.y as f32, at.z as f32];
    let [x, y, z] = std::array::from_fn(|row| {
        (0..3).map(|k| eye.seen[k][row] * at[k]).sum::<f32>() + eye.seen[3][row]
    });
    assert!((eye.near..=eye.far).contains(&-z), "it is drawn at {z}");
    let high = -z * (eye.fov / 2.0).tan();
    [x / (high * wide), y / high]
}

/// The turn that stands the part on its side.
const ON_SIDE: Matrix = [
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [-1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

#[test]
fn a_place_out_of_the_picture_is_glided_to_with_the_whole_part_in_view() {
    for held in [part::PLACED, ON_SIDE] {
        for size in SIZES {
            for far in [P3::new(300.0, 15.0, 71.0), P3::new(30.0, -200.0, -90.0)] {
                let mut window = window(held);
                window.update(Message::View(Act::Sized(size)));
                let was = window.looking.aim;
                mark(&mut window, far);
                assert_eq!(window.looking.marked, Some(far));
                assert!(
                    window.looking.glide.is_some(),
                    "the eye glides, and does not jump"
                );
                assert_eq!(window.looking.aim, was);
                window.glided(VIEW_GLIDE * 2.0);
                let corners = (0..8).map(|n| {
                    let on = |bit: usize, long: f64| if n & bit == 0 { 0.0 } else { long };
                    P3::new(on(1, 80.0), on(2, 60.0), on(4, -12.0))
                });
                for at in corners.chain([far]) {
                    let on = pictured(&window, window.looking.aim, at);
                    assert!(on.iter().all(|c| c.abs() < 1.0), "{at:?} is at {on:?}");
                }
            }
        }
    }
}

#[test]
fn a_place_in_sight_leaves_the_eye_alone() {
    let mut window = window(part::PLACED);
    let epoch = window.looking.aim_epoch;
    let on_top = P3::new(30.0, 20.0, 0.0);
    mark(&mut window, on_top);
    assert!(window.looking.glide.is_none());
    assert_eq!(window.looking.aim_epoch, epoch);
    // And so does its mark going.
    mark(&mut window, on_top);
    assert_eq!(window.looking.marked, None);
    assert!(window.looking.glide.is_none());
}

#[test]
fn a_place_at_the_foot_of_a_wall_is_seen_past_it() {
    let mut window = window(part::PLACED);
    // At the wall of the middle hole, seen from straight over the plate.
    window.update(Message::View(Act::Moved(Preset::Top.aim())));
    mark(&mut window, P3::new(43.0, 30.0, -7.0));
    assert!(window.looking.glide.is_none());
}

#[test]
fn a_place_on_a_surface_of_the_report_is_unmarked_as_any_other() {
    let mut window = window(part::PLACED);
    let was = window.looking.aim;
    let at = P3::new(20.0, 25.0, -12.0);
    let press = |window: &mut Window| {
        window.update(Message::Surface(0, Some(at)));
        window.work();
        window.glided(VIEW_GLIDE * 2.0);
    };
    press(&mut window);
    assert_eq!(window.looking.marked, Some(at));
    assert_ne!(window.looking.aim, was);
    press(&mut window);
    assert_eq!((window.looking.marked, window.looking.aim), (None, was));
}

#[test]
fn a_place_behind_the_part_is_looked_at_from_where_it_is_not_hidden() {
    for held in [part::PLACED, ON_SIDE] {
        let mut window = window(held);
        for (at, normal) in [
            (P3::new(20.0, 25.0, -12.0), [0.0, 0.0, -1.0]),
            (P3::new(30.0, 60.0, -6.0), [0.0, 1.0, 0.0]),
            (P3::new(80.0, 30.0, -6.0), [1.0, 0.0, 0.0]),
        ] {
            // Seen from the far side of the plate.
            let away =
                std::array::from_fn(|row| -(0..3).map(|k| held[k][row] * normal[k]).sum::<f32>());
            window.update(Message::View(Act::Moved(Aim::along(away).unwrap())));
            mark(&mut window, at);
            assert!(window.looking.glide.is_some(), "{at:?}");
            window.glided(VIEW_GLIDE * 2.0);
            let toward = window.looking.aim.toward();
            let out: f32 = (0..3).map(|k| -away[k] * toward[k]).sum();
            assert!(out > 0.0, "{at:?} is looked at from {toward:?}");
            // From there it is in sight.
            let there = window.looking.aim;
            window.see(at);
            window.work();
            assert!(window.looking.glide.is_none());
            assert_eq!(window.looking.aim, there);
            mark(&mut window, at);
            window.glided(VIEW_GLIDE * 2.0);
        }
    }
}

#[test]
fn a_way_found_too_late_moves_no_eye() {
    let below = P3::new(20.0, 25.0, -12.0);
    let press = |window: &mut Window| window.update(Message::Mark(Mark::place(below)));
    // Its mark is gone, or the eye was moved, before the way was found.
    let mut window = window(part::PLACED);
    let was = window.looking.aim;
    press(&mut window);
    press(&mut window);
    window.work();
    assert_eq!(window.target_aim(), was);
    press(&mut window);
    let moved = Aim { back: 0.8, ..was };
    window.update(Message::View(Act::Moved(moved)));
    window.work();
    assert_eq!(window.target_aim(), moved);
}

#[test]
fn unmarking_a_place_takes_the_eye_back_unless_it_was_moved_since() {
    let far = P3::new(300.0, 15.0, 71.0);
    let near = Aim {
        back: 0.4,
        pan: [0.2, 0.1, 0.0],
        ..Aim::default()
    };
    let mut window = window(part::PLACED);
    window.update(Message::View(Act::Moved(near)));
    mark(&mut window, far);
    window.glided(VIEW_GLIDE * 2.0);
    mark(&mut window, far);
    window.glided(VIEW_GLIDE * 2.0);
    assert_eq!(window.looking.aim, near);

    // From one place to another and back is back to the start, and so is
    // a mark taken away before the eye has come to the place.
    mark(&mut window, far);
    window.glided(VIEW_GLIDE * 0.5);
    let other = P3::new(-300.0, 15.0, 71.0);
    mark(&mut window, other);
    window.glided(VIEW_GLIDE * 0.5);
    mark(&mut window, other);
    window.glided(VIEW_GLIDE * 2.0);
    assert_eq!(window.looking.aim, near);

    // Moved by hand, or to a view, it stays.
    for moved in [
        Message::View(Act::Moved(Aim::default())),
        Message::View(Act::Preset(Preset::Top)),
    ] {
        window.update(Message::View(Act::Moved(near)));
        mark(&mut window, far);
        window.glided(VIEW_GLIDE * 2.0);
        window.update(moved);
        window.glided(VIEW_GLIDE * 2.0);
        let left = window.looking.aim;
        mark(&mut window, far);
        window.glided(VIEW_GLIDE * 2.0);
        assert_eq!(window.looking.aim, left);
    }
}

#[test]
fn an_eye_that_went_to_a_place_does_not_follow_the_tool_until_it_is_played() {
    let mut window = opened(Show::Part(playable("a.part", 1)));
    assert!(!window.seeing());
    mark(&mut window, P3::new(300.0, 15.0, 71.0));
    assert!(window.seeing());
    window.update(Message::Play(play::Act::Toggle));
    assert!(!window.seeing());
}
