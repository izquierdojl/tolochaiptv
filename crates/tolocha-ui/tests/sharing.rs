//! Specification 005, block B: the "Sharing" page (FR-020, FR-021, FR-026, FR-032, FR-033).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_ui::controllers::sharing::{
    DeviceRow, Group, KEYPAD_ERASE, KEYPAD_JOIN, SharingEffect as E, SharingFocus as F,
    SharingPage as P, SharingProblem, SharingView, Then,
};
use tolocha_ui::input::{Action, Direction};

fn mv(v: &mut SharingView, d: Direction) {
    v.apply(Action::MoveFocus(d));
}

fn ok(v: &mut SharingView) -> E {
    v.apply(Action::Activate)
}

fn device(n: u8) -> DeviceRow {
    DeviceRow {
        id: [n; 16],
        name: format!("equipo {n}"),
        connected: false,
        last_contact: String::new(),
    }
}

fn grouped() -> SharingView {
    SharingView::new(
        "PC",
        Group {
            in_group: true,
            devices: vec![device(1), device(2)],
            ..Group::default()
        },
    )
}

#[test]
fn the_first_time_it_explains_what_is_shared_and_waits() {
    let mut v = SharingView::new("PC", Group::default());
    assert_eq!((v.page(), v.focused()), (&P::Off, F::Show));
    assert_eq!(ok(&mut v), E::Changed);
    assert_eq!(
        (v.page(), v.focused()),
        (&P::Consent(Then::Show), F::Cancel)
    );
    assert_eq!(ok(&mut v), E::Changed);
    assert_eq!(v.page(), &P::Off, "cancel is what OK does by default");
    ok(&mut v);
    mv(&mut v, Direction::Right);
    assert_eq!(ok(&mut v), E::ShowCode);
    v.code_ready("01234567");
    assert_eq!((v.page(), v.code()), (&P::ShowCode, "01234567"));
    assert_eq!(v.apply(Action::Back), E::CancelCode);
    assert_eq!(v.page(), &P::Off);
}

#[test]
fn a_used_code_leads_to_the_group() {
    let mut v = grouped();
    assert_eq!(v.focused(), F::Remove(0));
    assert_eq!(v.start(Then::Show), E::ShowCode, "no explaining twice");
    v.code_over(true);
    assert_eq!(v.page(), &P::Group);
    v.start(Then::Show);
    v.code_over(false);
    assert_eq!(v.group().problem, Some(SharingProblem::CodeExpired));
}

#[test]
fn the_code_is_typed_with_digits_alone() {
    let mut v = SharingView::new("PC", Group::default());
    v.start(Then::Enter);
    mv(&mut v, Direction::Right);
    assert_eq!(ok(&mut v), E::Search);
    assert_eq!((v.page(), v.focused()), (&P::Search, F::Cancel));
    v.set_found(vec!["Salón".into()]);
    mv(&mut v, Direction::Up);
    assert_eq!(v.focused(), F::Found(0));
    ok(&mut v);
    assert_eq!((v.page(), v.focused()), (&P::EnterCode, F::Key(0)));
    for d in [1, 2, 3, 4, 5, 6, 7] {
        v.apply(Action::DigitInput(d));
    }
    assert_eq!(v.press(KEYPAD_JOIN), E::Changed, "not complete");
    v.apply(Action::DigitInput(8));
    assert_eq!(v.focused(), F::Key(KEYPAD_JOIN));
    assert_eq!(
        ok(&mut v),
        E::Join {
            found: 0,
            code: "12345678".into()
        }
    );
    assert_eq!(v.page(), &P::Joining);
    v.join_failed(SharingProblem::WrongCode);
    assert_eq!((v.page(), v.typed()), (&P::EnterCode, ""));
    v.press(0);
    v.press(KEYPAD_ERASE);
    assert_eq!(v.typed(), "");
    v.joined();
    assert_eq!(v.page(), &P::Group);
}

#[test]
fn the_keypad_is_reached_with_the_arrows() {
    let mut v = SharingView::new("PC", Group::default());
    v.start(Then::Enter);
    v.accept();
    v.set_found(vec!["a".into()]);
    v.choose(0);
    mv(&mut v, Direction::Down);
    mv(&mut v, Direction::Right);
    assert_eq!(v.focused(), F::Key(4));
    ok(&mut v);
    assert_eq!(v.typed(), "5");
    for _ in 0..4 {
        mv(&mut v, Direction::Down);
    }
    assert_eq!(v.focused(), F::Cancel);
    mv(&mut v, Direction::Up);
    assert_eq!(v.focused(), F::Key(10));
}

#[test]
fn removing_and_leaving_ask_with_cancel_first() {
    let mut v = grouped();
    assert_eq!(ok(&mut v), E::Changed);
    assert_eq!((v.page(), v.focused()), (&P::ConfirmRemove(0), F::Cancel));
    ok(&mut v);
    assert_eq!(v.page(), &P::Group);
    v.ask_remove(1);
    mv(&mut v, Direction::Right);
    assert_eq!(ok(&mut v), E::Remove([2; 16]));
    v.ask_leave();
    assert_eq!(v.focused(), F::Cancel);
    mv(&mut v, Direction::Right);
    assert_eq!(ok(&mut v), E::Leave);
    assert_eq!(v.page(), &P::Off);
}

#[test]
fn what_arrives_does_not_move_the_focus_or_touch_the_name_being_written() {
    let mut v = grouped();
    for _ in 0..3 {
        mv(&mut v, Direction::Down);
    }
    assert_eq!(v.focused(), F::SyncNow);
    let mut group = v.group().clone();
    group.devices[0].connected = true;
    group.devices.push(device(3));
    v.set_group(group.clone());
    assert_eq!(v.focused(), F::SyncNow);
    assert_eq!(ok(&mut v), E::SyncNow);

    v.ask_rename();
    v.set_new_name("Sala");
    v.set_group(group);
    assert_eq!((v.page(), v.new_name()), (&P::Rename, "Sala"));
    assert!(v.text_focused());
    assert_eq!(v.accept(), E::Rename("Sala".into()));

    // Taken out from elsewhere: the page follows.
    v.set_group(Group {
        problem: Some(SharingProblem::Removed),
        ..Group::default()
    });
    assert_eq!(v.page(), &P::Off);
}

/// FR-024 and FR-030: the warnings about the whole group, and where a received list comes
/// from, are in the views.
#[test]
fn deleting_and_copies_say_what_sharing_means() {
    let app = include_str!("../ui/app.slint");
    assert_eq!(app.matches("This affects all your devices.").count(), 2);
    let playlists = include_str!("../ui/views/playlists.slint");
    assert!(playlists.contains("Copy from {}"));
    let form = include_str!("../ui/views/playlist_form.slint");
    assert!(form.contains("this device becomes the one the others copy it from"));
}

#[test]
fn a_search_that_finds_nobody_says_what_to_check() {
    let mut v = SharingView::new("sala", Group::default());
    v.start(Then::Enter);
    v.accept();
    assert_eq!(*v.page(), P::Search);
    assert!(!v.nobody_found());
    v.search_takes_long();
    assert!(v.nobody_found());
    v.set_found(vec!["caja".into()]);
    assert!(!v.nobody_found());
}
