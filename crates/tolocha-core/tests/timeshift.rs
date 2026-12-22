//! How far behind live the channel is and how far it may jump (specification 003, US3;
//! data-model.md "Desplazamiento temporal").
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use tolocha_core::ports::Clock;
use tolocha_core::testing::FakeClock;
use tolocha_core::timeshift::{MAX_BEHIND, STEP, Timeshift, Window};

fn secs(s: f64) -> Duration {
    Duration::from_secs_f64(s)
}

fn window(start: i64, position: i64, end: i64) -> Window {
    Window {
        start_ms: start * 1000,
        position_ms: position * 1000,
        end_ms: end * 1000,
    }
}

fn watching(start: i64, position: i64, end: i64) -> Timeshift {
    let mut shift = Timeshift::default();
    shift.set_window(window(start, position, end));
    shift
}

#[test]
fn constants() {
    assert_eq!(STEP, secs(5.0));
    assert_eq!(MAX_BEHIND, secs(60.0));
}

#[test]
fn rewinding_takes_a_step_of_what_the_buffer_has() {
    let mut shift = watching(100, 140, 143);
    assert_eq!(shift.rewind(), Some(-5000));
    assert_eq!(shift.behind(), secs(5.0));

    let mut short = watching(100, 102, 105);
    assert_eq!(short.rewind(), Some(-2000));
    assert_eq!(short.behind(), secs(2.0));
}

#[test]
fn rewinding_stops_at_sixty_seconds_behind() {
    let mut shift = watching(0, 200, 203);
    for _ in 0..12 {
        assert_eq!(shift.rewind(), Some(-5000));
    }
    assert_eq!(shift.behind(), MAX_BEHIND);
    assert_eq!(shift.rewind(), None);
}

#[test]
fn jumps_under_half_a_second_are_not_sent() {
    let mut shift = Timeshift::default();
    assert_eq!(shift.rewind(), None, "nothing buffered yet");
    shift.set_window(Window {
        start_ms: 1000,
        position_ms: 1400,
        end_ms: 3000,
    });
    assert_eq!(shift.rewind(), None);
    assert_eq!(shift.behind(), Duration::ZERO);
}

#[test]
fn forwarding_goes_no_further_than_live() {
    let mut shift = watching(100, 140, 143);
    assert_eq!(shift.forward(), None, "already live, the margin stays");
    shift.rewind();
    shift.set_window(window(100, 135, 148));
    assert_eq!(shift.forward(), Some(5000));
    assert_eq!(shift.behind(), Duration::ZERO);

    let mut short = watching(100, 102, 105);
    short.rewind();
    assert_eq!(short.forward(), Some(2000));
}

#[test]
fn forwarding_stays_inside_the_buffer() {
    let mut shift = watching(100, 140, 143);
    shift.rewind();
    shift.set_window(window(100, 135, 138));
    assert_eq!(shift.forward(), Some(3000));
    assert_eq!(shift.behind(), secs(2.0));
}

#[test]
fn the_position_follows_each_jump_before_the_engine_reports_it() {
    let mut shift = watching(100, 108, 110);
    assert_eq!(shift.rewind(), Some(-5000));
    assert_eq!(shift.rewind(), Some(-3000));
    assert_eq!(shift.rewind(), None);
}

#[test]
fn resuming_adds_the_time_paused() {
    let clock = FakeClock::new(tolocha_core::model::Timestamp(0));
    let mut shift = watching(100, 140, 143);
    assert!(!shift.paused());
    shift.pause(clock.monotonic());
    assert!(shift.paused());
    clock.advance(secs(7.0));
    assert_eq!(shift.behind(), Duration::ZERO, "counted on resume");
    shift.resume(clock.monotonic());
    assert!(!shift.paused());
    assert_eq!(shift.behind(), secs(7.0));
    shift.resume(clock.monotonic());
    assert_eq!(shift.behind(), secs(7.0));
}

#[test]
fn a_reset_goes_back_to_live_with_an_empty_buffer() {
    let clock = FakeClock::new(tolocha_core::model::Timestamp(0));
    let mut shift = watching(100, 140, 143);
    shift.rewind();
    shift.pause(clock.monotonic());
    shift.reset();
    assert_eq!(shift.behind(), Duration::ZERO);
    assert!(!shift.paused());
    assert_eq!(shift.rewind(), None);
}

/// With the buffer full, what can be jumped to may start after the position (the next key frame):
/// the engine ignores jumps to before it, so they must not be counted.
#[test]
fn jumps_never_land_before_what_can_be_jumped_to() {
    let mut shift = watching(100, 140, 143);
    for _ in 0..4 {
        shift.rewind();
    }
    shift.set_window(window(127, 120, 163));
    assert_eq!(shift.rewind(), None);
    assert_eq!(
        shift.forward(),
        Some(7000),
        "up to the first reachable point"
    );
    assert_eq!(shift.behind(), secs(13.0));

    let mut short = watching(100, 140, 143);
    short.rewind();
    short.set_window(window(142, 135, 148));
    assert_eq!(short.forward(), None, "it would jump past live");
    assert_eq!(short.behind(), secs(5.0));
}
