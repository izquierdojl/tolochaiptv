#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_ui::controllers::browse::{GroupRef, Target};
use tolocha_ui::controllers::confirm::{Confirm, ConfirmEffect};
use tolocha_ui::controllers::context_menu::{ContextMenu, MenuEffect, MenuItem};
use tolocha_ui::input::{Action, Direction};

fn target(group: GroupRef, available: bool) -> Target {
    Target {
        key: "name:uno".parse().unwrap(),
        name: "Uno".into(),
        channel: available.then_some(3),
        group,
        row: 0,
    }
}

#[test]
fn items_depend_on_the_row() {
    let items = |t, fav, n| ContextMenu::for_target(t, fav, n).map(|m| m.items().to_vec());
    assert_eq!(
        items(target(GroupRef::Playlist(0), true), false, 0),
        Some(vec![MenuItem::AddFavorite])
    );
    assert_eq!(
        items(target(GroupRef::Favorites, true), true, 2),
        Some(vec![MenuItem::RemoveFavorite, MenuItem::Move])
    );
    assert_eq!(
        items(target(GroupRef::Favorites, false), true, 1),
        Some(vec![MenuItem::RemoveFavorite])
    );
    assert_eq!(
        items(target(GroupRef::Recent, true), false, 0),
        Some(vec![MenuItem::AddFavorite, MenuItem::ClearHistory])
    );
    assert_eq!(
        items(target(GroupRef::Recent, false), false, 0),
        Some(vec![MenuItem::ClearHistory])
    );
    assert_eq!(items(target(GroupRef::Playlist(0), false), false, 0), None);
}

#[test]
fn keys_move_choose_and_close() {
    let mut m = ContextMenu::for_target(target(GroupRef::Favorites, true), true, 3).unwrap();
    assert_eq!(m.apply(Action::MoveFocus(Direction::Up)), MenuEffect::None);
    assert_eq!(
        m.apply(Action::MoveFocus(Direction::Down)),
        MenuEffect::Changed
    );
    assert_eq!(
        m.apply(Action::MoveFocus(Direction::Down)),
        MenuEffect::None
    );
    assert_eq!(
        m.apply(Action::Activate),
        MenuEffect::Chosen(MenuItem::Move)
    );
    assert_eq!(m.choose(0), MenuEffect::Chosen(MenuItem::RemoveFavorite));
    assert_eq!(m.choose(9), MenuEffect::None);
    assert_eq!(m.apply(Action::Back), MenuEffect::Close);
    assert_eq!(m.target().name, "Uno");
}

#[test]
fn confirm_starts_on_cancel() {
    let mut c = Confirm::default();
    assert!(!c.confirm_focused());
    assert_eq!(c.apply(Action::Activate), ConfirmEffect::Cancelled);
    assert_eq!(
        c.apply(Action::MoveFocus(Direction::Right)),
        ConfirmEffect::Changed
    );
    assert_eq!(c.apply(Action::Activate), ConfirmEffect::Confirmed);
    assert_eq!(c.apply(Action::Back), ConfirmEffect::Cancelled);
    assert_eq!(
        c.apply(Action::MoveFocus(Direction::Left)),
        ConfirmEffect::Changed
    );
    assert!(!c.confirm_focused());
}
