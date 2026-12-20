#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use tolocha_ui::controllers::browse::{Browse, BrowseEffect, Column, TopBarItem};
use tolocha_ui::input::{Action, Direction};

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
        .map(|&g| b.snapshot().groups[g].name.clone())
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
        BrowseEffect::TopBar(TopBarItem::AddPlaylist)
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
    assert_eq!(b.current_group_index(), Some(b.visible_groups()[1] as u32));
    assert_eq!(b.hidden_mask(), [false; 3]);
}
