//! T033 — spatial focus, focus memory, digit buffer and zapping throttle.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use tolocha_ui::focus::{DigitBuffer, FocusMemory, Rect, ZapThrottle, nearest};
use tolocha_ui::input::Direction as D;

fn grid() -> Vec<((u8, u8), Rect)> {
    let mut v = Vec::new();
    for row in 0..3u8 {
        for col in 0..3u8 {
            v.push((
                (col, row),
                Rect::new(f32::from(col) * 110.0, f32::from(row) * 60.0, 100.0, 50.0),
            ));
        }
    }
    v
}

#[test]
fn moves_to_the_neighbour_in_each_direction() {
    let g = grid();
    let center = Rect::new(110.0, 60.0, 100.0, 50.0);
    let others: Vec<_> = g.iter().copied().filter(|(id, _)| *id != (1, 1)).collect();
    assert_eq!(nearest(center, D::Right, &others), Some((2, 1)));
    assert_eq!(nearest(center, D::Left, &others), Some((0, 1)));
    assert_eq!(nearest(center, D::Up, &others), Some((1, 0)));
    assert_eq!(nearest(center, D::Down, &others), Some((1, 2)));
}

#[test]
fn edges_have_no_neighbour() {
    let g = grid();
    let corner = Rect::new(0.0, 0.0, 100.0, 50.0);
    let others: Vec<_> = g.iter().copied().filter(|(id, _)| *id != (0, 0)).collect();
    assert_eq!(nearest(corner, D::Left, &others), None);
    assert_eq!(nearest(corner, D::Up, &others), None);
    assert_eq!(
        nearest(corner, D::Next, &others),
        None,
        "tab order is not spatial"
    );
}

#[test]
fn moving_between_columns_keeps_the_height() {
    // Groups column (rows of 48) and a channels column to its right.
    let group_row = Rect::new(0.0, 5.0 * 48.0, 300.0, 48.0);
    let channels: Vec<_> = (0..12u8)
        .map(|i| (i, Rect::new(320.0, f32::from(i) * 48.0, 600.0, 48.0)))
        .collect();
    assert_eq!(nearest(group_row, D::Right, &channels), Some(5));
}

#[test]
fn focus_is_restored_per_view() {
    let mut memory: FocusMemory<&str, u32> = FocusMemory::default();
    memory.remember("browse", 12);
    memory.remember("settings", 3);
    memory.remember("browse", 14);
    assert_eq!(memory.restore(&"browse"), Some(14));
    assert_eq!(memory.restore(&"settings"), Some(3));
    memory.forget(&"settings");
    assert_eq!(memory.restore(&"settings"), None);
}

#[test]
fn digits_commit_on_activate_or_timeout() {
    let t0 = Instant::now();
    let mut b = DigitBuffer::default();
    b.push(1, t0);
    b.push(2, t0 + Duration::from_millis(400));
    assert_eq!(b.pending(), "12");
    assert_eq!(
        b.poll(t0 + Duration::from_millis(1500)),
        None,
        "1.5 s counts from the last digit"
    );
    assert_eq!(b.poll(t0 + Duration::from_millis(1900)), Some(12));
    assert_eq!(b.pending(), "");

    b.push(4, t0);
    assert_eq!(b.commit(), Some(4));
    assert_eq!(b.commit(), None);
}

#[test]
fn digits_are_limited_to_five() {
    let t0 = Instant::now();
    let mut b = DigitBuffer::default();
    for d in [1, 2, 3, 4, 5, 6, 7] {
        b.push(d, t0);
    }
    assert_eq!(b.commit(), Some(12_345));
    b.push(0, t0);
    assert_eq!(b.commit(), None, "channel 0 does not exist");
}

#[test]
fn fast_repeats_are_deferred_until_release() {
    let t0 = Instant::now();
    let mut z = ZapThrottle::default();
    let at = |ms| t0 + Duration::from_millis(ms);
    assert_eq!(z.press(1, at(0)), Some(1));
    assert_eq!(z.press(1, at(100)), Some(1));
    assert_eq!(z.press(1, at(200)), Some(1));
    assert_eq!(z.press(1, at(300)), None);
    assert_eq!(z.press(1, at(400)), None);
    assert_eq!(z.release(), Some(2));
    assert_eq!(z.release(), None);
}

#[test]
fn slow_presses_zap_immediately() {
    let t0 = Instant::now();
    let mut z = ZapThrottle::default();
    for i in 0..10u64 {
        assert_eq!(z.press(-1, t0 + Duration::from_millis(i * 600)), Some(-1));
    }
    assert_eq!(z.release(), None);
}
