//! Specification 005, block D: the "Backup" page (FR-046, FR-047, FR-049).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_ui::controllers::backup::{
    BackupEffect, BackupError, BackupFocus as F, BackupPage, BackupView, Outcome, Summary,
};
use tolocha_ui::input::{Action, Direction};

fn down(v: &mut BackupView) {
    v.apply(Action::MoveFocus(Direction::Down));
}

fn ok(v: &mut BackupView) -> BackupEffect {
    v.apply(Action::Activate)
}

fn summary() -> Summary {
    Summary {
        device_name: "PC".into(),
        date: "2026-12-23".into(),
        lists: vec!["Casa".into()],
        without_content: vec![],
    }
}

#[test]
fn exporting_asks_for_the_password_twice() {
    let mut v = BackupView::new(false);
    assert_eq!((v.page(), v.focused()), (&BackupPage::Home, F::Export));
    ok(&mut v);
    assert_eq!((v.page(), v.focused()), (&BackupPage::Export, F::Password));
    assert!(v.text_focused());
    v.set_password("corta");
    v.set_again("corta");
    assert_eq!(v.save(), BackupEffect::Changed);
    assert_eq!(v.error(), Some(BackupError::WeakPassword));
    v.set_password("una contraseña");
    assert_eq!(v.save(), BackupEffect::Changed);
    assert_eq!(v.error(), Some(BackupError::Mismatch));
    v.set_again("una contraseña");
    assert_eq!(
        v.save(),
        BackupEffect::Save {
            password: "una contraseña".into()
        }
    );
    assert!(v.working());
    assert_eq!(v.apply(Action::Back), BackupEffect::None, "busy");
    v.finished(Outcome::Saved {
        without_content: vec!["Enorme".into()],
    });
    assert_eq!(v.page(), &BackupPage::Home);
    assert!(matches!(v.outcome(), Some(Outcome::Saved { .. })));
}

#[test]
fn importing_shows_what_the_file_has_before_touching_anything() {
    let mut v = BackupView::new(false);
    down(&mut v);
    assert_eq!(v.focused(), F::Import);
    assert_eq!(ok(&mut v), BackupEffect::ChooseFile);
    // The application reads the header first.
    v.chosen();
    assert_eq!(
        (v.page(), v.focused()),
        (&BackupPage::Password, F::Password)
    );
    v.set_password("una contraseña");
    assert_eq!(
        v.open(),
        BackupEffect::Open {
            password: "una contraseña".into()
        }
    );
    v.failed(BackupError::WrongPassword);
    assert_eq!(v.page(), &BackupPage::Password);
    assert_eq!(v.error(), Some(BackupError::WrongPassword));
    v.opened(summary());
    assert_eq!(
        (v.page(), v.focused()),
        (&BackupPage::Summary, F::Combine),
        "by default"
    );
    assert_eq!(ok(&mut v), BackupEffect::Import { replace: false });
    v.finished(Outcome::Imported);
    assert_eq!(v.outcome(), Some(&Outcome::Imported));
}

#[test]
fn replacing_is_confirmed_with_cancel_first() {
    let mut v = BackupView::new(false);
    v.chosen();
    v.opened(summary());
    down(&mut v);
    assert_eq!(v.focused(), F::Replace);
    ok(&mut v);
    assert_eq!((v.page(), v.focused()), (&BackupPage::Confirm, F::Cancel));
    ok(&mut v);
    assert_eq!(v.page(), &BackupPage::Summary);
    v.replace();
    down(&mut v);
    assert_eq!(ok(&mut v), BackupEffect::Import { replace: true });
}

#[test]
fn in_a_group_there_is_no_replacing() {
    let mut v = BackupView::new(true);
    v.chosen();
    v.opened(summary());
    down(&mut v);
    assert_eq!(v.focused(), F::Cancel);
    assert_eq!(v.replace(), BackupEffect::None);
}

#[test]
fn back_goes_one_step_and_forgets_the_password() {
    let mut v = BackupView::new(false);
    ok(&mut v);
    v.set_password("secreta secreta");
    assert_eq!(v.apply(Action::Back), BackupEffect::Changed);
    assert_eq!(v.page(), &BackupPage::Home);
    assert_eq!(v.password(), "");
    assert_eq!(v.apply(Action::Back), BackupEffect::Close);
}

#[test]
fn a_television_without_a_picker_is_told() {
    let mut v = BackupView::new(false);
    down(&mut v);
    ok(&mut v);
    v.failed(BackupError::NoPicker);
    assert_eq!(v.page(), &BackupPage::Home);
    assert_eq!(v.error(), Some(BackupError::NoPicker));
}
