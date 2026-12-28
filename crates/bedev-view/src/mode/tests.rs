use std::path::PathBuf;
use std::sync::Arc;

use bedev_project::{Line, Scope};
use iced::keyboard::{key::Named, Key, Modifiers};

use super::*;
use crate::jobs::Answer;
use crate::proposing::tests::{bare, window, LIBRARY};
use crate::tests::{named, plate};
use crate::Message;

fn open_form(window: &mut Window) {
    window.update(Message::Add(adding::Act::Open));
}

fn propose(window: &mut Window) {
    let asks = crate::proposing::Act::Ask(Scope::Project);
    window.update(Message::Propose(asks));
}

fn pick(window: &mut Window) {
    window.update(Message::Picked(PathBuf::from("a.step")));
}

/// What Escape does, done.
fn escape(window: &mut Window) {
    let escape = Key::Named(Named::Escape);
    let said = window.key(&escape, Modifiers::empty(), false);
    window.update(said.expect("Escape gives something up"));
}

/// A window on the plate with its run, and what points that run at
/// another hole.
fn retargeting() -> (Window, properties::Retarget) {
    let mut window = window(Some(LIBRARY));
    window.update(Message::Reloaded(plate(|text| text)));
    let run = |e: &crate::outline::Entry| e.placed.line == Line::Run;
    let run = window.entries().iter().position(run).expect("a run");
    let target = properties::run_target(&window.entries()[run]).expect("it is pointed");
    let retarget = properties::Retarget {
        run,
        field: target.field,
        names: target.may,
    };
    (window, retarget)
}

/// A window on the plate with no machine named, so that nothing can be
/// proposed for it yet.
fn unnamed() -> Window {
    let mut window = window(Some(LIBRARY));
    let text = window
        .held()
        .unwrap()
        .replace("machine \"mill.machine\"\n", "");
    let read = crate::watch::Unplanned::of(&text).unwrap();
    window.update(Message::Unplanned(Arc::new(read)));
    window
}

#[test]
fn a_form_and_a_proposal_each_end_the_other() {
    let mut window = window(Some(LIBRARY));
    open_form(&mut window);
    assert!(window.mode.adding().is_some());

    // Asked for, a proposal is all that is on.
    propose(&mut window);
    assert!(window.mode.adding().is_none());
    assert!(matches!(
        window.mode.proposing().unwrap().state,
        State::Asked { .. }
    ));
    let (serial, job) = window.project.jobs.taken::<Proposes>().unwrap();

    // A form opened over it ends it: what comes of it is nothing, and
    // the form given up leaves nothing on.
    open_form(&mut window);
    assert!(window.mode.proposing().is_none());
    assert!(matches!(&window.mode, Mode::Adding { waits: None, .. }));
    let came = crate::proposing::draft(&Proposes {
        file: crate::proposing::tests::plate_file(),
        ..job
    });
    window.answer(Answer::of::<Proposes>(serial, Ok(came)));
    assert!(matches!(&window.mode, Mode::Adding { waits: None, .. }));
    escape(&mut window);
    assert!(matches!(window.mode, Mode::Choosing));
    assert!(window.project.jobs.taken::<Proposes>().is_none());
}

#[test]
fn a_proposal_looked_over_is_ended_by_a_form_and_does_not_come_back() {
    let mut window = window(Some(LIBRARY));
    crate::proposing::tests::proposed(&mut window);
    assert!(matches!(
        window.mode.proposing().unwrap().state,
        State::Came(_)
    ));
    open_form(&mut window);
    assert!(matches!(&window.mode, Mode::Adding { waits: None, .. }));
    escape(&mut window);
    assert!(matches!(window.mode, Mode::Choosing));
}

#[test]
fn a_face_asked_for_ends_a_form_or_a_proposal_and_either_ends_it() {
    let mut window = window(Some(LIBRARY));
    open_form(&mut window);
    window.update(Message::Facing(true));
    assert!(window.mode.facing() && window.mode.adding().is_none());
    assert!(window.facing_banner().is_some());

    open_form(&mut window);
    assert!(window.mode.adding().is_some() && !window.mode.facing());
    assert!(window.facing_banner().is_none());

    window.update(Message::Facing(true));
    propose(&mut window);
    assert!(window.mode.proposing().is_some() && !window.mode.facing());
    let asked = window.project.jobs.taken::<Proposes>();
    assert!(asked.is_some());

    window.update(Message::Facing(true));
    assert!(window.mode.facing() && window.mode.proposing().is_none());
    // Given up, nothing of the proposal is back.
    escape(&mut window);
    assert!(matches!(window.mode, Mode::Choosing));
}

#[test]
fn a_face_pressed_while_a_proposal_was_looked_over_still_gives_a_setup() {
    let mut window = window(Some(LIBRARY));
    crate::proposing::tests::proposed(&mut window);
    window.update(Message::Facing(true));
    assert!(window.mode.proposing().is_none());
    let hole = named(&window, "Blind");
    window.update(Message::Choose(hole));
    assert_eq!(window.face(), Some(hole));
    window.update(Message::Add(adding::Act::SetupFacing(hole)));
    assert!(!window.mode.facing());
    assert!(matches!(&window.mode, Mode::Adding { waits: None, .. }));
}

#[test]
fn a_run_pointed_anew_is_ended_by_each_of_the_others_and_ends_them() {
    let (mut window, retarget) = retargeting();
    let point = |window: &mut Window| {
        window.update(Message::Retarget(Some(retarget)));
        assert_eq!(window.mode.retarget(), Some(retarget));
    };
    point(&mut window);
    open_form(&mut window);
    assert!(window.mode.retarget().is_none() && window.mode.adding().is_some());
    point(&mut window);
    assert!(window.mode.adding().is_none());

    propose(&mut window);
    assert!(window.mode.retarget().is_none() && window.mode.proposing().is_some());
    window.project.jobs.taken::<Proposes>().unwrap();
    point(&mut window);
    assert!(window.mode.proposing().is_none());

    window.update(Message::Facing(true));
    assert!(window.mode.retarget().is_none() && window.mode.facing());
    point(&mut window);
    assert!(!window.mode.facing());

    pick(&mut window);
    assert!(window.mode.retarget().is_none() && window.mode.importing().is_some());
    point(&mut window);
    assert!(window.mode.importing().is_none());
    escape(&mut window);
    assert!(matches!(window.mode, Mode::Choosing));
}

#[test]
fn a_file_picked_to_import_ends_what_was_on_and_each_of_the_others_ends_it() {
    let mut window = window(Some(LIBRARY));
    // A form.
    open_form(&mut window);
    pick(&mut window);
    assert!(window.mode.importing().is_some() && window.mode.adding().is_none());
    let (look, _) = window.project.jobs.taken::<import::Look>().unwrap();
    let epoch = window.looking.aim_epoch;
    open_form(&mut window);
    assert!(window.mode.adding().is_some() && window.mode.importing().is_none());
    // The project's view takes back the window's eye, and a look that
    // comes late is nothing.
    assert_ne!(window.looking.aim_epoch, epoch);
    let looked = crate::preview::Looked::of(crate::preview::tests::boxed());
    window.answer(Answer::of::<import::Look>(look, Ok(Ok(looked))));
    assert!(window.mode.adding().is_some() && window.mode.importing().is_none());

    // A proposal: what comes of it after the file is picked is nothing.
    propose(&mut window);
    let (serial, job) = window.project.jobs.taken::<Proposes>().unwrap();
    pick(&mut window);
    assert!(window.mode.importing().is_some() && window.mode.proposing().is_none());
    let came = crate::proposing::draft(&Proposes {
        file: crate::proposing::tests::plate_file(),
        ..job
    });
    window.answer(Answer::of::<Proposes>(serial, Ok(came)));
    assert!(window.mode.importing().is_some() && window.mode.proposing().is_none());
    window.project.jobs.taken::<import::Look>().unwrap();
    propose(&mut window);
    assert!(window.mode.proposing().is_some() && window.mode.importing().is_none());
    assert!(window.project.jobs.taken::<import::Look>().is_none());

    // A face asked for.
    window.update(Message::Facing(true));
    pick(&mut window);
    assert!(window.mode.importing().is_some() && !window.mode.facing());
    window.update(Message::Facing(true));
    assert!(window.mode.facing() && window.mode.importing().is_none());

    // Another file picked is the one imported.
    pick(&mut window);
    window.update(Message::Picked(PathBuf::from("b.step")));
    let (_, look) = window.project.jobs.taken::<import::Look>().unwrap();
    assert_eq!(look.step, PathBuf::from("b.step"));
    // Given up, nothing that was ended is back.
    escape(&mut window);
    assert!(matches!(window.mode, Mode::Choosing));
}

#[test]
fn a_proposal_that_cannot_be_made_waits_under_the_form_it_offers() {
    let mut window = unnamed();
    propose(&mut window);
    assert!(matches!(
        window.mode.proposing().unwrap().state,
        State::Cannot
    ));
    // The form it offers is all that is on, and given up, the proposal
    // is back as it was asked for.
    open_form(&mut window);
    assert!(window.mode.adding().is_some() && window.mode.proposing().is_none());
    escape(&mut window);
    let back = window.mode.proposing().expect("it is back");
    assert!(matches!(back.state, State::Cannot));
    assert_eq!(back.scope, Scope::Project);

    // A statement put in leaves the form, and the proposal is back:
    // once what it lacked is there, it is asked for again.
    open_form(&mut window);
    let form = window.take_adding().expect("a form");
    assert!(matches!(
        window.mode.proposing().unwrap().state,
        State::Cannot
    ));
    // A form whose statement could not be planned is put back over it.
    window.begin_adding(form);
    assert!(matches!(&window.mode, Mode::Adding { waits: Some(_), .. }));
    assert!(window.take_adding().is_some());
    window.update(Message::Reloaded(plate(bare)));
    assert_eq!(window.cannot(), None);
    window.update(Message::Propose(crate::proposing::Act::Again));
    assert!(window.project.jobs.taken::<Proposes>().is_some());
    assert!(matches!(
        window.mode.proposing().unwrap().state,
        State::Asked { .. }
    ));
}

#[test]
fn a_proposal_that_waits_on_the_library_gives_way_to_what_is_chosen() {
    use crate::proposing::Cannot;
    // With no library yet nothing can be proposed, and what says so
    // says to save a chosen from its properties.
    let mut window = window(None);
    propose(&mut window);
    assert!(matches!(window.cannot(), Some(Cannot::NoLibrary(_))));
    assert!(matches!(
        window.mode.proposing().unwrap().state,
        State::Cannot
    ));
    // A statement chosen, its properties are what is on.
    let chosen = crate::outline::nth(window.entries(), Line::Curve, 0).unwrap();
    window.choose(chosen);
    assert!(matches!(window.mode, Mode::Choosing));
    assert_eq!(window.looking.chosen, Some(chosen));

    // One that waits on a machine is not given up by a choice: the
    // form it offers puts the machine in.
    let mut window = unnamed();
    propose(&mut window);
    window.choose(chosen);
    assert!(matches!(
        window.mode.proposing().unwrap().state,
        State::Cannot
    ));
}

#[test]
fn a_place_marked_is_marked_no_longer_when_escape_gives_up_what_is_chosen() {
    let mut window = window(Some(LIBRARY));
    let surface = crate::outline::nth(window.entries(), Line::Curve, 0).unwrap();
    let at = bedev_math::P3::new(1.0, 2.0, 3.0);
    window.update(Message::Surface(surface, Some(at)));
    assert_eq!(window.looking.marked, Some(at));
    escape(&mut window);
    assert_eq!((window.looking.marked, window.looking.chosen), (None, None));
    // A place marked with nothing chosen is given up by it too.
    window.looking.marked = Some(at);
    escape(&mut window);
    assert_eq!(window.looking.marked, None);
}

#[test]
fn a_proposal_that_waited_under_a_form_goes_with_the_form_when_another_mode_begins() {
    let mut window = unnamed();
    propose(&mut window);
    open_form(&mut window);
    assert!(matches!(&window.mode, Mode::Adding { waits: Some(_), .. }));
    pick(&mut window);
    assert!(window.mode.importing().is_some());
    escape(&mut window);
    assert!(matches!(window.mode, Mode::Choosing));

    propose(&mut window);
    open_form(&mut window);
    window.update(Message::Facing(true));
    escape(&mut window);
    assert!(matches!(window.mode, Mode::Choosing));
}

#[test]
fn a_project_opened_ends_whatever_was_on() {
    let begun: [fn(&mut Window); 4] = [open_form, propose, pick, |window| {
        window.update(Message::Facing(true));
    }];
    for begin in begun {
        let mut window = window(Some(LIBRARY));
        begin(&mut window);
        assert!(!matches!(window.mode, Mode::Choosing));
        window.opened(plate(bare), PathBuf::from("other.part"), &[]);
        assert!(matches!(window.mode, Mode::Choosing));
        assert!(window.project.jobs.taken::<Proposes>().is_none());
        assert!(window.project.jobs.taken::<import::Look>().is_none());
    }
}
