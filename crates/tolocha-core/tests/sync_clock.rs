//! Specification 005, R-64: the hybrid logical clock that orders every change.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::sync::clock::{DeviceId, HybridClock, Stamp};

const A: DeviceId = DeviceId([1; 16]);
const B: DeviceId = DeviceId([2; 16]);

#[test]
fn order_is_time_then_counter_then_device() {
    let s = |ms, counter, device| Stamp {
        ms,
        counter,
        device,
    };
    assert!(s(1, 9, B) < s(2, 0, A));
    assert!(s(2, 0, B) < s(2, 1, A));
    assert!(s(2, 1, A) < s(2, 1, B));
}

#[test]
fn stamps_always_grow_even_with_a_slow_clock() {
    let mut clock = HybridClock::new(A);
    let first = clock.tick(1000);
    assert_eq!((first.ms, first.counter, first.device), (1000, 0, A));
    let same = clock.tick(1000);
    assert_eq!((same.ms, same.counter), (1000, 1));
    let back = clock.tick(10);
    assert!(back > same, "the system clock went back");
    let later = clock.tick(2000);
    assert_eq!((later.ms, later.counter), (2000, 0));
}

#[test]
fn what_is_received_is_surpassed() {
    let mut mine = HybridClock::new(A);
    let theirs = Stamp {
        ms: 5_000,
        counter: 3,
        device: B,
    };
    mine.observe(theirs);
    assert!(mine.tick(1_000) > theirs);
}

#[test]
fn the_oldest_stamp_loses_to_any_change() {
    assert!(Stamp::OLDEST < HybridClock::new(A).tick(0));
}
