//! Holding "OK" (contracts/input-actions.md).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_ui::controllers::long_press::LongPress;
use tolocha_ui::input::Action;

#[test]
fn a_short_press_activates_on_release() {
    let mut p = LongPress::default();
    p.press();
    assert_eq!(p.release(), Some(Action::Activate));
    assert_eq!(p.timeout(), None);
}

#[test]
fn holding_opens_the_context_menu_and_the_release_does_nothing() {
    let mut p = LongPress::default();
    p.press();
    assert_eq!(p.timeout(), Some(Action::ContextMenu));
    assert_eq!(p.release(), None);
}
