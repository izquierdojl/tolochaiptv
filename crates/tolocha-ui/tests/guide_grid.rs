//! Specification 005, US3: the grid of a folder. Time goes left to right, channels top to
//! bottom; the reference hour only changes with left and right.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::guide::schedule::Slot;
use tolocha_ui::controllers::grid::{ChannelInfo, Folder, Grid, GridEffect, SPAN};
use tolocha_ui::input::{Action, Direction, InputContext, Key, KeyPress, map_key};

const DAY: i64 = 86_400;
const H: i64 = 3600;
const M: i64 = 60;
/// Day 100 at 12:10 UTC.
const NOW: i64 = 100 * DAY + 12 * H + 10 * M;
const NOON: i64 = 100 * DAY + 12 * H;

fn info(index: u32) -> ChannelInfo {
    ChannelInfo {
        number: index + 1,
        name: format!("Canal {index}"),
        // The third channel has no guide.
        guide: (index != 2).then_some(index + 100),
    }
}

fn slot(title: &str, start: i64, stop: i64) -> Slot {
    Slot {
        title: title.into(),
        start,
        stop,
    }
}

fn programmes(number: u32) -> Vec<Slot> {
    let n = number - 100;
    vec![
        slot(&format!("{n} mañana"), NOON - 2 * H, NOON),
        slot(&format!("{n} ahora"), NOON, NOON + H),
        // Half an hour without information.
        slot(&format!("{n} luego"), NOON + 90 * M, NOON + 2 * H),
        slot(&format!("{n} tarde"), NOON + 2 * H, NOON + 6 * H),
    ]
}

fn load(grid: &mut Grid) {
    while let Some(wanted) = grid.wanted() {
        let data = wanted.numbers.iter().map(|&n| (n, programmes(n))).collect();
        grid.loaded(&wanted, data);
    }
}

fn open() -> Grid {
    let folders = vec![
        Folder {
            name: "Cine".into(),
            channels: (0..40).collect(),
        },
        Folder {
            name: "Deporte".into(),
            channels: vec![50, 51],
        },
    ];
    let mut grid = Grid::new(folders, 0, 0, NOW, Box::new(info));
    grid.set_rows(5);
    load(&mut grid);
    grid
}

fn mv(direction: Direction) -> Action {
    Action::MoveFocus(direction)
}

fn focused_title(grid: &Grid) -> String {
    grid.focused_cell()
        .and_then(|c| c.title)
        .unwrap_or_else(|| "—".into())
}

#[test]
fn it_opens_now_on_the_channel_and_only_builds_what_is_seen() {
    let grid = open();
    assert_eq!(grid.start(), NOON, "half hours");
    assert_eq!(focused_title(&grid), "0 ahora");
    let rows = grid.visible();
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0].name, "Canal 0");
    let titles: Vec<_> = rows[0].cells.iter().map(|c| c.title.clone()).collect();
    assert_eq!(
        titles,
        [
            Some("0 ahora".to_owned()),
            None,
            Some("0 luego".to_owned()),
            Some("0 tarde".to_owned())
        ]
    );
    let first = &rows[0].cells[0];
    assert!(first.on_air && first.focused);
    assert_eq!((first.start, first.stop), (NOON, NOON + H));
    assert!((first.x - 0.0).abs() < 1e-6);
    assert!((first.width - H as f32 / SPAN as f32).abs() < 1e-6);
    // A channel without guide is a single cell.
    assert_eq!(rows[2].cells.len(), 1);
    assert_eq!(rows[2].cells[0].title, None);
    assert!(grid.wanted().is_none());
}

#[test]
fn up_and_down_keep_the_hour() {
    let mut grid = open();
    grid.apply(mv(Direction::Right));
    assert_eq!(focused_title(&grid), "—");
    grid.apply(mv(Direction::Right));
    assert_eq!(focused_title(&grid), "0 luego");
    grid.apply(mv(Direction::Down));
    assert_eq!(focused_title(&grid), "1 luego");
    grid.apply(mv(Direction::Down));
    assert_eq!(focused_title(&grid), "—", "no guide");
    grid.apply(mv(Direction::Down));
    assert_eq!(focused_title(&grid), "3 luego", "the hour did not move");
    grid.apply(Action::ChannelNext);
    load(&mut grid);
    assert_eq!(focused_title(&grid), "8 luego");
    assert_eq!(grid.visible().last().unwrap().name, "Canal 8");
}

#[test]
fn left_and_right_move_the_hours_and_now_returns() {
    let mut grid = open();
    for _ in 0..3 {
        grid.apply(mv(Direction::Right));
    }
    assert_eq!(focused_title(&grid), "0 tarde");
    assert_eq!(grid.start(), NOON, "still on screen");
    grid.apply(mv(Direction::Right));
    assert_eq!(focused_title(&grid), "—");
    assert!(grid.start() > NOON, "the hours moved with it");
    grid.apply(mv(Direction::Left));
    grid.apply(mv(Direction::Left));
    grid.apply(mv(Direction::Left));
    grid.apply(mv(Direction::Left));
    grid.apply(mv(Direction::Left));
    assert_eq!(focused_title(&grid), "0 mañana");
    assert!(grid.start() <= NOON - 2 * H);
    grid.apply(Action::Now);
    assert_eq!(
        (grid.start(), focused_title(&grid)),
        (NOON, "0 ahora".into())
    );
}

#[test]
fn a_programme_shows_its_data_and_one_on_air_can_be_watched_from_there() {
    let mut grid = open();
    grid.apply(mv(Direction::Down));
    for action in [Action::Activate, Action::ContextMenu, Action::ToggleInfo] {
        assert_eq!(
            grid.apply(action),
            GridEffect::Detail {
                number: 101,
                start: NOON,
                watch: Some(1),
            }
        );
    }
    grid.apply(mv(Direction::Right));
    grid.apply(mv(Direction::Right));
    assert_eq!(
        grid.apply(Action::Activate),
        GridEffect::Detail {
            number: 101,
            start: NOON + 90 * M,
            watch: None,
        }
    );
    // A channel without guide can still be watched from the hour that is now.
    grid.apply(Action::Now);
    grid.apply(mv(Direction::Down));
    assert_eq!(grid.apply(Action::Activate), GridEffect::Play(2));
    assert_eq!(grid.apply(Action::Back), GridEffect::Close);
    assert_eq!(grid.apply(Action::Guide), GridEffect::Close);
}

#[test]
fn nothing_is_played_while_the_programmes_are_read() {
    let folders = vec![Folder {
        name: "Cine".into(),
        channels: vec![0, 2],
    }];
    let mut grid = Grid::new(folders, 0, 0, NOW, Box::new(info));
    assert_eq!(grid.apply(Action::Activate), GridEffect::None);
    // Without a guide there is nothing to wait for.
    grid.apply(mv(Direction::Down));
    assert_eq!(grid.apply(Action::Activate), GridEffect::Play(2));
}

#[test]
fn the_folder_is_changed_from_above_the_grid() {
    let mut grid = open();
    assert_eq!(grid.folder(), "Cine");
    grid.apply(mv(Direction::Up));
    assert!(grid.header_focused());
    assert_eq!(grid.apply(mv(Direction::Right)), GridEffect::Changed);
    load(&mut grid);
    assert_eq!(grid.folder(), "Deporte");
    assert_eq!(grid.visible().len(), 2);
    assert_eq!(grid.apply(mv(Direction::Right)), GridEffect::None);
    grid.apply(mv(Direction::Down));
    assert!(!grid.header_focused());
    assert_eq!(focused_title(&grid), "50 ahora");
}

#[test]
fn the_pointer_picks_cells_and_scrolls() {
    let mut grid = open();
    assert_eq!(
        grid.choose(3, 0),
        GridEffect::Detail {
            number: 103,
            start: NOON,
            watch: Some(3),
        }
    );
    assert_eq!(focused_title(&grid), "3 ahora");
    grid.scroll_rows(10);
    load(&mut grid);
    assert_eq!(grid.visible()[0].name, "Canal 10");
    grid.scroll_hours(2);
    assert_eq!(grid.start(), NOON + H);
}

#[test]
fn keys_that_open_it() {
    for context in [InputContext::Browse, InputContext::Playback] {
        assert_eq!(
            map_key(KeyPress::plain(Key::Char('g')), context),
            Some(Action::Guide),
            "{context:?}"
        );
    }
}

#[test]
fn the_guide_button_is_only_there_with_a_guide() {
    use std::sync::Arc;
    use tolocha_ui::controllers::browse::{Browse, BrowseEffect, TopBarItem};

    let list = "#EXTM3U\n#EXTINF:-1,Uno\nhttp://a.test/1\n";
    let snapshot = Arc::new(tolocha_core::m3u::parse(list.as_bytes()).unwrap());
    let mut browse = Browse::new(snapshot, false);
    assert_eq!(browse.apply(Action::Guide), BrowseEffect::None);
    browse.set_guide(true);
    assert_eq!(
        browse.apply(Action::Guide),
        BrowseEffect::TopBar(TopBarItem::Guide)
    );
}
