//! Specification 005: what is on now and next, when to look again, and when a guide is renewed
//! (data-model.md; research.md R-61 and R-62).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::guide::schedule::{
    GuideState, Slot, after_attempt, guide_due, next_refresh, now_next,
};
use tolocha_core::model::{GuideMode, Timestamp};

fn slot(start: i64, stop: i64) -> Slot {
    Slot {
        title: format!("at {start}"),
        start,
        stop,
    }
}

#[test]
fn now_next_and_gaps() {
    let list = [slot(100, 200), slot(200, 300), slot(400, 500)];
    let at = |t| {
        let found = now_next(&list, t);
        (found.current.map(|s| s.start), found.next.map(|s| s.start))
    };
    assert_eq!(at(0), (None, Some(100)));
    assert_eq!(at(100), (Some(100), Some(200)));
    assert_eq!(at(200), (Some(200), Some(400)));
    assert_eq!(at(350), (None, Some(400)), "a gap");
    assert_eq!(at(500), (None, None), "expired");
}

#[test]
fn the_next_look_is_when_something_changes_in_steps_of_15_seconds() {
    let a = now_next(&[slot(0, 100), slot(100, 200)], 10);
    let b = now_next(&[slot(50, 90)], 10);
    assert_eq!(next_refresh([&a, &b].into_iter(), 10), Some(60));
    assert_eq!(next_refresh([&a].into_iter(), 10), Some(105));
    assert_eq!(next_refresh([].into_iter(), 10), None);
}

const HOUR: i64 = 3_600_000;

fn state(mode: GuideMode) -> GuideState {
    GuideState {
        mode,
        has_url: true,
        success_at: None,
        attempted_at: None,
        attempts: 0,
    }
}

fn at(hours: i64) -> Timestamp {
    Timestamp::from_millis(hours * HOUR)
}

#[test]
fn once_a_day_and_only_when_turned_on() {
    for mode in [GuideMode::Ask, GuideMode::Off] {
        assert!(!guide_due(&state(mode), at(100)));
    }
    for mode in [GuideMode::Auto, GuideMode::Custom] {
        let mut s = state(mode);
        assert!(guide_due(&s, at(100)));
        s.has_url = false;
        assert!(!guide_due(&s, at(100)));
        s.has_url = true;
        after_attempt(&mut s, true, at(100));
        assert_eq!((s.success_at, s.attempts), (Some(at(100)), 0));
        assert!(!guide_due(&s, at(123)));
        assert!(guide_due(&s, at(124)));
    }
}

#[test]
fn three_failures_in_a_row_wait_for_a_day() {
    let mut s = state(GuideMode::Auto);
    after_attempt(&mut s, false, at(0));
    assert!(!guide_due(&s, Timestamp::from_millis(HOUR - 1)));
    assert!(guide_due(&s, at(1)));
    after_attempt(&mut s, false, at(1));
    assert!(guide_due(&s, at(2)));
    after_attempt(&mut s, false, at(2));
    assert_eq!(s.attempts, 3);
    assert!(!guide_due(&s, at(3)));
    assert!(!guide_due(&s, at(25)));
    assert!(guide_due(&s, at(26)));
    // The count starts again after a day, and it survives a restart because it is stored.
    after_attempt(&mut s, false, at(26));
    assert_eq!(s.attempts, 1);
    after_attempt(&mut s, true, at(27));
    assert_eq!(s.attempts, 0);
    assert_eq!(s.success_at, Some(at(27)));
}

#[test]
fn what_was_read_serves_a_little_before_and_after() {
    let list = [slot(100, 200), slot(200, 300), slot(300, 400)];
    let read = now_next(&list, 250);
    let at = |t| {
        let (current, next) = read.at(t);
        (current.map(|s| s.start), next.map(|s| s.start))
    };
    assert_eq!(at(250), (Some(200), Some(300)));
    assert_eq!(at(150), (Some(100), Some(200)), "behind the live point");
    assert_eq!(at(350), (Some(300), None));
    assert_eq!(at(400), (None, None), "expired: nothing is shown");
    assert!(!read.outdated(299));
    assert!(read.outdated(300));
}
