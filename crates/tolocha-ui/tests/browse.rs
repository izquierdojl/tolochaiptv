#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use slint::Model;
use tolocha_ui::controllers::browse::{
    Browse, BrowseEffect, Column, Entry, GroupRef, Rows, TopBarItem,
};
use tolocha_ui::input::{Action, Direction};
use tolocha_ui::models::marks::{self, Mark};
use tolocha_ui::models::{ChannelsModel, ResultsModel};

const LIST: &str = "#EXTM3U
#EXTINF:-1,Suelto 1
http://e/s1
#EXTINF:-1 group-title=\"Noticias\",N1
http://e/n1
#EXTINF:-1 group-title=\"Noticias\",N2
http://e/n2
#EXTINF:-1 group-title=\"Deportes\",D1
http://e/d1
";

fn browse(compact: bool) -> Browse {
    let snapshot = tolocha_core::m3u::parse(LIST.as_bytes()).unwrap();
    Browse::new(Arc::new(snapshot), compact)
}

fn names(b: &Browse) -> Vec<String> {
    b.visible_groups()
        .iter()
        .map(|&g| match g {
            GroupRef::Favorites => "★".to_owned(),
            GroupRef::Recent => "⟲".to_owned(),
            GroupRef::Playlist(g) => b.snapshot().groups[g].name.clone(),
        })
        .collect()
}

fn down() -> Action {
    Action::MoveFocus(Direction::Down)
}

#[test]
fn ungrouped_goes_last() {
    let b = browse(false);
    assert_eq!(names(&b), ["Noticias", "Deportes", ""]);
}

#[test]
fn desktop_moves_between_columns_and_plays() {
    let mut b = browse(false);
    assert_eq!(b.column(), Column::Channels);
    assert_eq!(b.apply(down()), BrowseEffect::Changed);
    let second = b.focused_channel().unwrap();
    assert_eq!(b.snapshot().channels[second as usize].name, "N2");
    assert_eq!(b.apply(down()), BrowseEffect::None, "stops at the end");
    assert_eq!(b.apply(Action::Activate), BrowseEffect::Play(second));

    assert_eq!(
        b.apply(Action::MoveFocus(Direction::Left)),
        BrowseEffect::Changed
    );
    assert_eq!(b.column(), Column::Groups);
    assert_eq!(b.apply(down()), BrowseEffect::GroupChanged);
    assert_eq!(b.channel_index(), 0);
    assert_eq!(b.apply(Action::Activate), BrowseEffect::Changed);
    assert_eq!(b.column(), Column::Channels);
    let d1 = b.focused_channel().unwrap();
    assert_eq!(b.snapshot().channels[d1 as usize].name, "D1");
}

#[test]
fn up_from_the_first_row_reaches_the_top_bar() {
    let mut b = browse(false);
    b.apply(Action::MoveFocus(Direction::Up));
    assert_eq!(b.column(), Column::TopBar);
    assert_eq!(
        b.apply(Action::Activate),
        BrowseEffect::TopBar(TopBarItem::Search)
    );
    b.apply(Action::MoveFocus(Direction::Right));
    assert_eq!(
        b.apply(Action::Activate),
        BrowseEffect::TopBar(TopBarItem::Playlists)
    );
    b.apply(Action::MoveFocus(Direction::Right));
    b.apply(Action::MoveFocus(Direction::Right));
    assert_eq!(
        b.apply(Action::Activate),
        BrowseEffect::TopBar(TopBarItem::Settings)
    );
    assert_eq!(
        b.apply(Action::OpenPlaylistSwitcher),
        BrowseEffect::TopBar(TopBarItem::Playlists)
    );
    b.apply(down());
    assert_eq!(b.column(), Column::Channels);
}

#[test]
fn compact_shows_one_screen_and_back_returns_to_groups() {
    let mut b = browse(true);
    assert_eq!(b.column(), Column::Groups);
    assert!(!b.showing_channels());
    assert_eq!(
        b.apply(Action::MoveFocus(Direction::Right)),
        BrowseEffect::None
    );
    b.apply(Action::Activate);
    assert!(b.showing_channels());
    assert_eq!(b.column(), Column::Channels);
    assert_eq!(b.apply(Action::Back), BrowseEffect::Changed);
    assert!(!b.showing_channels());
    assert_eq!(b.apply(Action::Back), BrowseEffect::Exit);
}

#[test]
fn pointer_selection() {
    let mut b = browse(false);
    assert_eq!(b.select_group(1), BrowseEffect::GroupChanged);
    assert_eq!(b.column(), Column::Channels);
    let effect = b.select_channel(0);
    let BrowseEffect::Play(i) = effect else {
        panic!("{effect:?}")
    };
    assert_eq!(b.snapshot().channels[i as usize].name, "D1");
    assert_eq!(b.select_channel(9), BrowseEffect::None);
    assert_eq!(b.select_group(9), BrowseEffect::None);
}

#[test]
fn refresh_keeps_the_selected_group() {
    let mut b = browse(false);
    b.select_group(1);
    let updated = tolocha_core::m3u::parse(
        "#EXTM3U\n#EXTINF:-1 group-title=\"Deportes\",D1\nhttp://e/d1\n#EXTINF:-1 group-title=\"Cine\",C1\nhttp://e/c1\n"
            .as_bytes(),
    )
    .unwrap();
    b.set_snapshot(Arc::new(updated));
    assert_eq!(b.current_group().unwrap().name, "Deportes");
}

#[test]
fn open_search_and_reveal_a_channel() {
    let mut b = browse(true);
    assert_eq!(b.apply(Action::OpenSearch), BrowseEffect::OpenSearch);
    let d1 = b
        .snapshot()
        .channels
        .iter()
        .find(|c| c.name == "D1")
        .unwrap()
        .index;
    assert_eq!(b.reveal(d1), BrowseEffect::GroupChanged);
    assert_eq!(b.focused_channel(), Some(d1));
    assert!(b.showing_channels());
    assert_eq!(b.reveal(d1), BrowseEffect::Changed);
    assert!(
        matches!(b.visible_groups()[1], GroupRef::Playlist(g) if b.current_group_index() == Some(g as u32))
    );
    assert_eq!(b.hidden_mask(), [false; 3]);
}

fn entry(b: &Browse, name: &str) -> Entry {
    let c = b
        .snapshot()
        .channels
        .iter()
        .find(|c| c.name == name)
        .unwrap();
    Entry {
        key: c.key.clone(),
        name: c.name.clone(),
        channel: Some(c.index),
    }
}

fn gone(name: &str) -> Entry {
    Entry {
        key: format!("name:{}", name.to_lowercase()).parse().unwrap(),
        name: name.into(),
        channel: None,
    }
}

fn row_names(b: &Browse) -> Vec<String> {
    match b.rows() {
        Rows::Entries(e) => e.iter().map(|e| e.name.clone()).collect(),
        Rows::Range(r) => r
            .map(|i| b.snapshot().channels[i as usize].name.clone())
            .collect(),
    }
}

#[test]
fn special_groups_come_first_only_when_not_empty() {
    let mut b = browse(false);
    let n2 = entry(&b, "N2");
    b.set_specials(vec![n2.clone()], vec![]);
    assert_eq!(names(&b), ["★", "Noticias", "Deportes", ""]);
    b.set_specials(vec![n2.clone()], vec![entry(&b, "D1")]);
    assert_eq!(names(&b), ["★", "⟲", "Noticias", "Deportes", ""]);
    assert!(b.is_favorite(&n2.key));
    b.set_specials(vec![], vec![]);
    assert_eq!(names(&b), ["Noticias", "Deportes", ""]);
}

#[test]
fn toggle_favorite_on_the_focused_channel() {
    let mut b = browse(false);
    let n1 = entry(&b, "N1");
    assert_eq!(
        b.apply(Action::ToggleFavorite),
        BrowseEffect::ToggleFavorite {
            key: n1.key.clone(),
            name: "N1".into()
        }
    );
    b.apply(Action::MoveFocus(Direction::Left));
    assert_eq!(
        b.apply(Action::ToggleFavorite),
        BrowseEffect::None,
        "not on groups"
    );
}

#[test]
fn favorites_group_keeps_selection_and_shows_unavailable_rows() {
    let mut b = browse(false);
    b.set_specials(
        vec![entry(&b, "N2"), gone("Viejo"), entry(&b, "D1")],
        vec![],
    );
    b.select_group(0);
    assert_eq!(b.current_ref(), Some(GroupRef::Favorites));
    assert_eq!(row_names(&b), ["N2", "Viejo", "D1"]);
    b.apply(down());
    assert_eq!(b.focused_channel(), None, "No disponible");
    assert_eq!(b.apply(Action::Activate), BrowseEffect::None);
    let BrowseEffect::ContextMenu(target) = b.apply(Action::ContextMenu) else {
        panic!()
    };
    assert_eq!((target.name.as_str(), target.channel), ("Viejo", None));

    // Removing it keeps the group selected and focus on a valid row.
    b.set_specials(vec![entry(&b, "N2"), entry(&b, "D1")], vec![]);
    assert_eq!(b.current_ref(), Some(GroupRef::Favorites));
    assert_eq!(b.channel_index(), 1);
    // Removing the last favorite drops the group.
    b.set_specials(vec![], vec![]);
    assert_eq!(
        b.current_ref(),
        Some(GroupRef::Playlist(
            b.snapshot()
                .groups
                .iter()
                .position(|g| g.name == "Noticias")
                .unwrap()
        ))
    );
}

#[test]
fn recent_keeps_focus_on_the_same_channel_when_reordered() {
    let mut b = browse(false);
    b.set_specials(vec![], vec![entry(&b, "N1"), entry(&b, "D1")]);
    b.select_group(0);
    b.apply(down());
    let BrowseEffect::Play(d1) = b.apply(Action::Activate) else {
        panic!()
    };
    // D1 was played: it moves to the top of the history and keeps the focus.
    b.set_specials(vec![], vec![entry(&b, "D1"), entry(&b, "N1")]);
    assert_eq!(b.channel_index(), 0);
    assert_eq!(b.focused_channel(), Some(d1));
}

#[test]
fn move_mode_reorders_with_keys_and_cancel_restores() {
    let mut b = browse(false);
    b.set_specials(
        vec![entry(&b, "N1"), entry(&b, "N2"), entry(&b, "D1")],
        vec![],
    );
    b.select_group(0);
    assert_eq!(b.start_move(), BrowseEffect::Changed);
    assert!(b.moving());
    assert_eq!(
        b.apply(Action::MoveItem(Direction::Down)),
        BrowseEffect::GroupChanged
    );
    assert_eq!(
        b.apply(Action::MoveItem(Direction::Down)),
        BrowseEffect::GroupChanged
    );
    assert_eq!(
        b.apply(Action::MoveItem(Direction::Down)),
        BrowseEffect::None
    );
    assert_eq!(row_names(&b), ["N2", "D1", "N1"]);
    let BrowseEffect::Reordered(keys) = b.apply(Action::Activate) else {
        panic!()
    };
    assert_eq!(keys.len(), 3);
    assert!(!b.moving());

    b.start_move();
    b.apply(Action::MoveItem(Direction::Up));
    assert_eq!(row_names(&b), ["N2", "N1", "D1"]);
    assert_eq!(b.apply(Action::Back), BrowseEffect::GroupChanged);
    assert_eq!(row_names(&b), ["N2", "D1", "N1"], "cancel restores");
    assert_eq!(b.channel_index(), 2, "focus follows the item");
}

#[test]
fn move_needs_the_favorites_group_and_two_items() {
    let mut b = browse(false);
    assert_eq!(b.start_move(), BrowseEffect::None);
    b.set_specials(vec![entry(&b, "N1")], vec![]);
    b.select_group(0);
    assert_eq!(b.start_move(), BrowseEffect::None);
}

#[test]
fn drag_and_click_in_move_mode() {
    let mut b = browse(false);
    b.set_specials(
        vec![entry(&b, "N1"), entry(&b, "N2"), entry(&b, "D1")],
        vec![],
    );
    b.select_group(0);
    let BrowseEffect::Reordered(_) = b.drag_favorite(0, 5) else {
        panic!()
    };
    assert_eq!(row_names(&b), ["N2", "D1", "N1"], "clamped to the end");
    assert_eq!(b.drag_favorite(1, 0), BrowseEffect::None);
    b.start_move();
    assert_eq!(
        b.select_channel(0),
        BrowseEffect::GroupChanged,
        "click drops there"
    );
    assert_eq!(row_names(&b), ["N1", "N2", "D1"]);
}

#[test]
fn resume_banner_is_focused_and_plays_once() {
    let mut b = browse(false);
    let d1 = entry(&b, "D1");
    b.set_resume(Some(d1.clone()));
    assert_eq!(b.column(), Column::Resume);
    assert_eq!(b.resume(), Some(&d1));
    b.apply(Action::MoveFocus(Direction::Up));
    assert_eq!(b.column(), Column::TopBar);
    b.apply(down());
    assert_eq!(b.column(), Column::Resume);
    assert_eq!(
        b.apply(Action::Activate),
        BrowseEffect::Play(d1.channel.unwrap())
    );
    assert!(b.resume().is_none());
    assert_eq!(b.column(), Column::Channels);
}

#[test]
fn unavailable_resume_is_not_offered() {
    let mut b = browse(false);
    b.set_resume(Some(gone("Viejo")));
    assert!(b.resume().is_none());
    assert_eq!(b.column(), Column::Channels);
}

#[test]
fn hiding_groups_rebuilds_the_list() {
    let mut b = browse(false);
    b.apply(Action::MoveFocus(Direction::Left));
    b.apply(down());
    assert_eq!(b.current_group().unwrap().name, "Deportes");
    b.set_hidden(["noticias".to_owned()].into());
    assert_eq!(names(&b), ["Deportes", ""]);
    assert_eq!(
        b.current_group().unwrap().name,
        "Deportes",
        "selection kept"
    );
    b.set_hidden(["deportes".to_owned(), "noticias".to_owned()].into());
    assert_eq!(names(&b), [""]);
}

fn index(b: &Browse, name: &str) -> u32 {
    entry(b, name).channel.unwrap()
}

#[test]
fn player_zaps_through_the_selected_group_and_returns_to_it() {
    let mut b = browse(false);
    let (n1, n2, d1) = (index(&b, "N1"), index(&b, "N2"), index(&b, "D1"));
    assert_eq!(b.zap_list(), [n1, n2], "Noticias");
    assert_eq!(b.group_channels(d1), [d1]);
    assert_eq!(
        b.by_number(index(&b, "D1") + 1),
        Some(d1),
        "position number"
    );
    assert_eq!(b.by_number(999), None);

    // From the favorites group, zapping skips unavailable entries.
    b.set_specials(
        vec![entry(&b, "D1"), gone("Viejo"), entry(&b, "N1")],
        vec![],
    );
    b.select_group(0);
    assert_eq!(b.zap_list(), [d1, n1]);
    assert_eq!(b.return_to(n1), BrowseEffect::Changed);
    assert_eq!(b.channel_index(), 2, "stays in favorites");
    assert_eq!(b.column(), Column::Channels);
    assert_eq!(
        b.return_to(n2),
        BrowseEffect::GroupChanged,
        "not a favorite"
    );
    assert_eq!(row_names(&b), ["N1", "N2"]);
    assert_eq!(b.channel_index(), 1);

    b.set_hidden(["deportes".to_owned()].into());
    assert_eq!(b.by_number(index(&b, "D1") + 1), None, "hidden group");
}

// --- Side list of the player (specification 003, US1) ---

fn index_of(b: &Browse, name: &str) -> u32 {
    let at = b.snapshot().channels.iter().position(|c| c.name == name);
    u32::try_from(at.unwrap()).unwrap()
}

fn focused_name(b: &Browse) -> String {
    b.focused_target().unwrap().name
}

fn left() -> Action {
    Action::MoveFocus(Direction::Left)
}

#[test]
fn the_side_list_opens_on_the_folder_of_the_playing_channel() {
    for compact in [false, true] {
        let mut b = browse(compact);
        let n2 = index_of(&b, "N2");
        b.enter_side(n2);
        assert!(b.side());
        assert!(b.showing_channels());
        assert_eq!(b.column(), Column::Channels);
        assert_eq!(focused_name(&b), "N2");

        b.leave_side();
        assert!(!b.side());
        assert_eq!(b.compact(), compact);
    }
}

#[test]
fn the_side_list_moves_between_folders_and_channels() {
    let mut b = browse(false);
    b.enter_side(index_of(&b, "N1"));
    b.apply(Action::MoveFocus(Direction::Up));
    assert_eq!(b.column(), Column::Channels, "no top bar above");
    assert_eq!(b.apply(left()), BrowseEffect::Changed);
    assert_eq!(b.column(), Column::Groups);
    assert!(!b.showing_channels());
    b.apply(Action::MoveFocus(Direction::Up));
    assert_eq!(b.column(), Column::Groups);
    b.apply(down());
    b.apply(Action::MoveFocus(Direction::Right));
    assert_eq!(focused_name(&b), "D1");
    assert!(b.showing_channels());
    assert_eq!(
        b.apply(Action::Activate),
        BrowseEffect::Play(index_of(&b, "D1"))
    );
    assert!(b.side(), "playing keeps it open");
    assert_eq!(b.apply(Action::Back), BrowseEffect::Changed);
    assert_eq!(b.column(), Column::Groups);
    assert_eq!(b.apply(Action::Back), BrowseEffect::Exit);
}

#[test]
fn the_side_list_has_the_folders_of_the_main_view() {
    let mut b = browse(false);
    let n1 = index_of(&b, "N1");
    let key = b.snapshot().channels[n1 as usize].key.clone();
    let entry = Entry {
        key,
        name: "N1".into(),
        channel: Some(n1),
    };
    b.set_specials(vec![entry.clone()], vec![entry]);
    b.set_hidden(["deportes".to_owned()].into());
    let before = names(&b);
    b.enter_side(n1);
    assert_eq!(names(&b), before);
    assert_eq!(before, ["★", "⟲", "Noticias", ""]);
    b.set_resume(None);
    assert!(b.resume().is_none());
}

#[test]
fn a_refresh_keeps_the_focused_channel() {
    let mut b = browse(false);
    b.enter_side(index_of(&b, "N2"));
    let refreshed = LIST.replace(
        "#EXTINF:-1 group-title=\"Noticias\",N1",
        "#EXTINF:-1 group-title=\"Noticias\",N0\nhttp://e/n0\n#EXTINF:-1 group-title=\"Noticias\",N1",
    );
    let snapshot = tolocha_core::m3u::parse(refreshed.as_bytes()).unwrap();
    b.set_snapshot(Arc::new(snapshot));
    assert_eq!(focused_name(&b), "N2");
}

#[test]
fn leaving_returns_to_the_channel_in_the_folder_it_was_chosen_from() {
    let mut b = browse(false);
    let n2 = index_of(&b, "N2");
    b.enter_side(n2);
    let folder = b.current_ref().unwrap();
    b.apply(left());
    b.apply(down());
    b.leave_side();
    b.return_to_in(folder, n2);
    assert_eq!(b.current_ref(), Some(folder));
    assert_eq!(focused_name(&b), "N2");
    assert_eq!(b.column(), Column::Channels);
}

/// Specification 004, FR-021: every list shows how far each video was seen.
#[test]
fn rows_show_the_progress_of_videos() {
    let mut b = browse(false);
    let snapshot = Arc::clone(b.snapshot());
    let key = |i: u32| snapshot.channel(i).unwrap().key.clone();
    let channels = ChannelsModel::new(&b);
    let shown = |m: &ChannelsModel, row: usize| {
        let item = m.row_data(row).unwrap();
        (item.progress, item.watched)
    };
    // The first group, Noticias: N1 and N2, channels 1 and 2 of the snapshot.
    let first = b.zap_list()[0];
    let second = b.zap_list()[1];
    marks::replace([(key(first), Mark::Partial(40))]);
    assert_eq!(shown(&channels, 0), (40, false));
    assert_eq!(shown(&channels, 1), (0, false));

    // Updated in place while the list exists, also the side list of the player.
    marks::set(key(second), Some(Mark::Watched));
    channels.mark_changed(&key(second));
    assert_eq!(shown(&channels, 1), (0, true));
    marks::set(key(first), None);
    channels.mark_changed(&key(first));
    assert_eq!(shown(&channels, 0), (0, false));

    // Favorites and recent too, even an entry that is gone.
    b.set_specials(
        vec![Entry {
            key: key(second),
            name: "N2".to_owned(),
            channel: None,
        }],
        Vec::new(),
    );
    let _ = b.select_group(0);
    channels.set(&b);
    assert_eq!(shown(&channels, 0), (0, true));
    marks::replace([]);
}

#[test]
fn search_results_show_the_progress_of_videos() {
    let snapshot = Arc::clone(browse(false).snapshot());
    let key = snapshot.channel(2).unwrap().key.clone();
    let results = ResultsModel::new(Arc::clone(&snapshot));
    results.set(Arc::clone(&snapshot), vec![2, 1]);
    marks::replace([(key, Mark::Partial(7))]);
    assert_eq!(results.row_data(0).unwrap().progress, 7);
    assert_eq!(results.row_data(1).unwrap().progress, 0);
    marks::replace([]);
}

/// Specification 005, FR-033: favorites and history that arrive from another device update
/// the rows without taking the focus away.
#[test]
fn what_arrives_from_another_device_keeps_the_focus() {
    let mut b = browse(false);
    b.apply(down());
    let focused = b.focused_channel().unwrap();
    let other = |index: u32| Entry {
        key: b.snapshot().channels[index as usize].key.clone(),
        name: b.snapshot().channels[index as usize].name.clone(),
        channel: Some(index),
    };
    let (favorites, recent) = (vec![other(0)], vec![other(3)]);
    b.set_specials(favorites, recent);
    assert_eq!(b.focused_channel(), Some(focused));
    assert_eq!(names(&b)[..2], ["★", "⟲"]);
}
