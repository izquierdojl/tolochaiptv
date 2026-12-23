//! Specification 004: jumping inside a film or an episode (research.md R-44 and R-49).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use tolocha_core::timeshift::Window;
use tolocha_core::video::{Direction, QUIET, Transport};

const TWO_HOURS: i64 = 7_200_000;

fn window(position_ms: i64) -> Window {
    Window {
        start_ms: position_ms - 5_000,
        position_ms,
        end_ms: position_ms + 30_000,
    }
}

fn at(position_ms: i64) -> (Transport, Instant) {
    let mut t = Transport::new(TWO_HOURS, true);
    t.set_window(window(position_ms));
    (t, Instant::now())
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn a_press_outside_the_bar_jumps_at_once() {
    let (mut t, now) = at(100_000);
    assert_eq!(t.step(Direction::Forward, false, false, now), Some(110_000));
    assert_eq!(t.shown_ms(), 110_000);
    assert_eq!(t.release(false), None, "nothing left to do");
    assert_eq!(t.next_deadline(), None);
}

#[test]
fn a_step_starts_from_where_it_is_going() {
    let (mut t, now) = at(100_000);
    t.step(Direction::Forward, false, false, now);
    // The engine still reports the old position.
    t.set_window(window(100_200));
    assert_eq!(
        t.step(Direction::Forward, false, false, now + ms(100)),
        None
    );
    assert_eq!(t.shown_ms(), 120_000);
    assert_eq!(t.release(false), Some(120_000));
    assert_eq!(t.release(false), None, "only once");
}

#[test]
fn much_later_it_starts_from_the_published_position() {
    let (mut t, now) = at(100_000);
    t.step(Direction::Forward, false, false, now);
    t.set_window(window(150_000));
    assert_eq!(t.shown_ms(), 150_000);
    assert_eq!(
        t.step(Direction::Back, false, false, now + ms(40_000)),
        Some(140_000)
    );
}

#[test]
fn jumps_stay_inside_the_video() {
    let (mut t, now) = at(4_000);
    assert_eq!(t.step(Direction::Back, false, false, now), Some(0));
    let (mut t, now) = at(TWO_HOURS - 3_000);
    let limit = TWO_HOURS - 1_000;
    assert_eq!(t.step(Direction::Forward, false, false, now), Some(limit));
    assert_eq!(
        t.step(Direction::Forward, false, false, now + ms(600)),
        None,
        "already there"
    );
    assert_eq!(t.seek_to(-5), Some(0));
    assert_eq!(t.seek_to(i64::MAX), Some(limit));
    let mut short = Transport::new(500, true);
    assert_eq!(short.seek_to(400), Some(0));
}

/// Holds an arrow with a repetition every `every` ms until the end; returns how long it took
/// and how many jumps were sent after the first one.
fn hold(every: u64) -> (Duration, usize) {
    let (mut t, start) = at(0);
    t.step(Direction::Forward, false, false, start);
    let (mut now, mut jumps) = (start + ms(600), 0);
    while t.shown_ms() < TWO_HOURS - 1_000 {
        jumps += usize::from(t.step(Direction::Forward, true, false, now).is_some());
        jumps += usize::from(t.tick(now).is_some());
        now += ms(every);
        assert!(now - start < Duration::from_secs(60), "too slow");
    }
    jumps += usize::from(t.release(false).is_some());
    (now - start, jumps)
}

#[test]
fn holding_crosses_a_film_in_less_than_thirty_seconds_with_one_jump() {
    for every in [33, 200] {
        let (took, jumps) = hold(every);
        assert!(took < Duration::from_secs(30), "{every}: {took:?}");
        assert!(took > Duration::from_secs(10), "{every}: {took:?}");
        assert_eq!(jumps, 1, "{every}");
    }
}

#[test]
fn holding_speeds_up_with_the_time_held() {
    let (mut t, now) = at(0);
    t.step(Direction::Forward, false, false, now);
    let mut moved = |from: u64, to: u64| {
        let before = t.shown_ms();
        for millis in (from..to).step_by(100) {
            t.step(Direction::Forward, true, false, now + ms(millis + 100));
        }
        t.shown_ms() - before
    };
    moved(0, 500);
    let slow = moved(500, 1500);
    moved(1500, 3000);
    let middle = moved(3000, 4000);
    moved(4000, 6000);
    let fast = moved(6000, 7000);
    assert_eq!((slow, middle, fast), (60_000, 240_000, 600_000));
}

#[test]
fn on_the_bar_a_press_only_moves_the_mark() {
    let (mut t, now) = at(100_000);
    assert_eq!(t.step(Direction::Forward, false, true, now), None);
    assert_eq!(t.shown_ms(), 110_000);
    assert!(t.pending());
    assert_eq!(
        t.release(true),
        None,
        "a single press can still be cancelled"
    );
    assert_eq!(t.next_deadline(), Some(now + QUIET));
    assert_eq!(t.tick(now + ms(499)), None);
    assert_eq!(t.tick(now + QUIET), Some(110_000));
    assert_eq!(t.tick(now + ms(2_000)), None);
}

#[test]
fn on_the_bar_confirming_or_ending_a_hold_jumps() {
    let (mut t, now) = at(100_000);
    t.step(Direction::Back, false, true, now);
    assert_eq!(t.commit(), Some(90_000));
    assert_eq!(t.commit(), None);

    let (mut t, now) = at(100_000);
    t.step(Direction::Forward, false, true, now);
    t.step(Direction::Forward, true, true, now + ms(400));
    assert!(t.release(true).is_some());
}

#[test]
fn a_pending_jump_can_be_cancelled() {
    let (mut t, now) = at(100_000);
    assert!(!t.cancel());
    t.step(Direction::Forward, false, true, now);
    assert!(t.cancel());
    assert_eq!(t.shown_ms(), 100_000);
    assert_eq!(t.tick(now + ms(1_000)), None);
    assert_eq!(t.next_deadline(), None);
}

#[test]
fn a_refused_jump_goes_back_to_the_real_position() {
    let (mut t, _now) = at(100_000);
    t.seek_to(900_000);
    t.refused();
    assert_eq!(t.shown_ms(), 100_000);
}

#[test]
fn the_bar_shows_what_is_loaded() {
    let (t, _now) = at(100_000);
    assert_eq!(t.loaded(), (95_000, 130_000));
    assert_eq!(t.duration_ms(), TWO_HOURS);
    assert!(t.seekable());
}
