//! Specification 005, US2: the programmes of one channel by days, with the one on now focused,
//! and the data of a programme.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::guide::Programme;
use tolocha_ui::controllers::guide::{DayName, Schedule, ScheduleEffect, day_start};
use tolocha_ui::input::{Action, Direction, InputContext, Key, KeyPress, map_key};

const DAY: i64 = 86_400;
const H: i64 = 3600;
/// Day 100 at 12:00 UTC.
const NOW: i64 = 100 * DAY + 12 * H;

fn utc(_: i64) -> i32 {
    0
}

fn programme(start: i64, stop: i64, title: &str) -> Programme {
    Programme {
        start,
        stop: Some(stop),
        title: title.into(),
        ..Programme::default()
    }
}

fn schedule() -> Schedule {
    let today = 100 * DAY;
    Schedule::new(
        "La Uno".into(),
        vec![
            programme(today - 2 * H, today + H, "Anoche"),
            programme(today + 11 * H, today + 13 * H, "Ahora"),
            programme(today + 13 * H, today + 14 * H, "Luego"),
            programme(today + 16 * H, today + 17 * H, "Tarde"),
            programme(today + DAY + 9 * H, today + DAY + 10 * H, "Mañana"),
        ],
        NOW,
        &utc,
    )
}

fn titles(s: &Schedule) -> Vec<String> {
    s.items()
        .iter()
        .map(|i| i.title.clone().unwrap_or_else(|| "—".into()))
        .collect()
}

fn mv(direction: Direction) -> Action {
    Action::MoveFocus(direction)
}

#[test]
fn it_opens_on_what_is_on_with_gaps_shown() {
    let s = schedule();
    assert_eq!(s.day_name(), DayName::Today);
    assert_eq!(
        titles(&s),
        ["Anoche", "—", "Ahora", "Luego", "—", "Tarde", "—"]
    );
    assert_eq!(s.focused(), 2);
    assert!(s.items()[2].current);
    assert_eq!(s.items().iter().filter(|i| i.current).count(), 1);
}

#[test]
fn days_go_left_and_right_and_programmes_up_and_down() {
    let mut s = schedule();
    assert_eq!(s.apply(mv(Direction::Down)), ScheduleEffect::Changed);
    assert_eq!(s.focused(), 3);
    s.apply(mv(Direction::Right));
    assert_eq!(s.day_name(), DayName::Tomorrow);
    assert_eq!(s.focused(), 0);
    assert!(titles(&s).contains(&"Mañana".to_owned()));
    assert_eq!(
        s.apply(mv(Direction::Right)),
        ScheduleEffect::None,
        "the last"
    );
    s.apply(mv(Direction::Left));
    assert_eq!((s.day_name(), s.focused()), (DayName::Today, 2));
    s.apply(mv(Direction::Left));
    assert_eq!(s.day_name(), DayName::Yesterday);
    assert_eq!(s.apply(mv(Direction::Left)), ScheduleEffect::None);
    s.apply(Action::Now);
    assert_eq!((s.day_name(), s.focused()), (DayName::Today, 2));
    // Pages, also with the channel keys.
    s.apply(Action::ChannelNext);
    assert_eq!(s.focused(), 6);
    s.apply(Action::ChannelPrev);
    assert_eq!(s.focused(), 0);
    assert_eq!(s.apply(mv(Direction::Up)), ScheduleEffect::None);
}

#[test]
fn a_programme_shows_its_data_and_back_returns() {
    let mut s = schedule();
    let start = 100 * DAY + 11 * H;
    assert_eq!(s.apply(Action::Activate), ScheduleEffect::Detail(start));
    assert_eq!(s.apply(Action::ContextMenu), ScheduleEffect::Detail(start));
    s.show_detail(programme(start, start + 2 * H, "Ahora"));
    assert_eq!(s.detail().unwrap().title, "Ahora");
    assert_eq!(s.apply(mv(Direction::Down)), ScheduleEffect::None);
    assert_eq!(s.apply(Action::Back), ScheduleEffect::Changed);
    assert!(s.detail().is_none());
    assert_eq!(s.focused(), 2);
    assert_eq!(s.apply(Action::Back), ScheduleEffect::Close);
    // A gap has no data to show; the pointer picks a row.
    assert_eq!(s.choose(1), ScheduleEffect::Changed);
    assert_eq!(s.choose(3), ScheduleEffect::Detail(100 * DAY + 13 * H));
}

#[test]
fn days_start_at_local_midnight_also_when_the_hour_changes() {
    // Spring: one hour is skipped on day 100 at 02:00 local, offset +1 → +2.
    let change = 100 * DAY + H;
    let offset = |t: i64| if t < change { 3600 } else { 7200 };
    let day = day_start(100 * DAY + 12 * H, &offset);
    assert_eq!(day, 100 * DAY - H);
    let next = day_start(day + 36 * H, &offset);
    assert_eq!(next - day, 23 * H);
    assert_eq!(day_start(100 * DAY, &utc), 100 * DAY);
    assert_eq!(day_start(100 * DAY - 1, &utc), 99 * DAY);
}

#[test]
fn keys_in_the_guide() {
    let key = |key| map_key(KeyPress::plain(key), InputContext::Guide);
    assert_eq!(key(Key::Home), Some(Action::Now));
    assert_eq!(key(Key::PageDown), Some(Action::ChannelNext));
    assert_eq!(key(Key::ChannelUp), Some(Action::ChannelPrev));
    assert_eq!(key(Key::Enter), Some(Action::Activate));
    assert_eq!(key(Key::Menu), Some(Action::ContextMenu));
    assert_eq!(key(Key::Escape), Some(Action::Back));
    assert_eq!(key(Key::Char('g')), Some(Action::Guide));
    assert_eq!(key(Key::Left), Some(mv(Direction::Left)));
}
