#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_ui::controllers::browse::{GroupRef, Target};
use tolocha_ui::controllers::confirm::{Confirm, ConfirmEffect};
use tolocha_ui::controllers::context_menu::{ContextMenu, MenuEffect, MenuItem, VideoItems};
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
    let items = |t, fav, n| {
        ContextMenu::for_target(t, fav, n, VideoItems::default()).map(|m| m.items().to_vec())
    };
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
    let mut m = ContextMenu::for_target(
        target(GroupRef::Favorites, true),
        true,
        3,
        VideoItems::default(),
    )
    .unwrap();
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

/// Specification 004, FR-017.
#[test]
fn a_video_left_halfway_can_be_seen_from_the_start() {
    let halfway = VideoItems {
        resumable: true,
        ..VideoItems::default()
    };
    let items = |t, fav, n| ContextMenu::for_target(t, fav, n, halfway).map(|m| m.items().to_vec());
    assert_eq!(
        items(target(GroupRef::Favorites, true), true, 2),
        Some(vec![
            MenuItem::RemoveFavorite,
            MenuItem::Move,
            MenuItem::FromStart
        ])
    );
    assert_eq!(
        items(target(GroupRef::Recent, true), false, 0),
        Some(vec![
            MenuItem::AddFavorite,
            MenuItem::FromStart,
            MenuItem::ClearHistory
        ])
    );
    // An entry that is gone cannot be played.
    assert_eq!(items(target(GroupRef::Playlist(0), false), false, 0), None);
}

/// Specification 004, FR-022, FR-029 and FR-030.
#[test]
fn a_video_is_marked_and_unmarked_by_hand() {
    let items = |video| {
        ContextMenu::for_target(target(GroupRef::Playlist(0), true), false, 0, video)
            .map(|m| m.items().to_vec())
            .unwrap()
    };
    // A live channel offers neither.
    assert_eq!(items(VideoItems::default()), [MenuItem::AddFavorite]);
    let unseen = VideoItems {
        can_mark_watched: true,
        ..VideoItems::default()
    };
    assert_eq!(
        items(unseen),
        [MenuItem::AddFavorite, MenuItem::MarkWatched]
    );
    let halfway = VideoItems {
        resumable: true,
        can_mark_watched: true,
        can_mark_unwatched: true,
    };
    assert_eq!(
        items(halfway),
        [
            MenuItem::AddFavorite,
            MenuItem::FromStart,
            MenuItem::MarkWatched,
            MenuItem::MarkUnwatched
        ]
    );
    let watched = VideoItems {
        can_mark_unwatched: true,
        ..VideoItems::default()
    };
    assert_eq!(
        items(watched),
        [MenuItem::AddFavorite, MenuItem::MarkUnwatched]
    );
}

#[test]
fn an_entry_that_is_gone_keeps_its_mark_within_reach() {
    let watched = VideoItems {
        can_mark_unwatched: true,
        ..VideoItems::default()
    };
    let menu = ContextMenu::for_target(target(GroupRef::Recent, false), false, 0, watched).unwrap();
    assert_eq!(
        menu.items(),
        [MenuItem::MarkUnwatched, MenuItem::ClearHistory]
    );
}
