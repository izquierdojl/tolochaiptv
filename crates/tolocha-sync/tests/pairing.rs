//! Specification 005, contracts/sync-protocol.md "Unión" (FR-020, FR-026).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use common::{device, eventually, join, raw};
use tolocha_core::ports::{SecretId, SecretStore};
use tolocha_core::sync::item::Kind;
use tolocha_sync::pairing::{ATTEMPTS, CODE_LIFE, Code};
use tolocha_sync::{Error, Event};

#[test]
fn a_code_has_8_digits_10_minutes_and_5_attempts() {
    let now = Instant::now();
    let mut code = Code::new(now).unwrap();
    assert_eq!(code.digits().len(), 8);
    assert!(code.digits().bytes().all(|b| b.is_ascii_digit()));
    for _ in 0..ATTEMPTS {
        assert!(code.attempt(now).is_some());
    }
    assert!(code.attempt(now).is_none());
    let mut old = Code::new(now).unwrap();
    assert!(
        old.attempt(now + CODE_LIFE - Duration::from_secs(1))
            .is_some()
    );
    assert!(old.attempt(now + CODE_LIFE).is_none());
}

#[test]
fn joining_brings_together_what_each_had() {
    let (a, b) = (device(1), device(2));
    a.list(1, "casa");
    b.list(2, "pueblo");
    b.favorite(2, "tvg:uno");
    join(&a, &b);
    assert!(b.has(1, Kind::List, ""));
    eventually("the first has the list of the new one", || {
        a.has(2, Kind::List, "") && a.has(2, Kind::Favorite, "tvg:uno")
    });
    assert!(a.sharing.in_group() && b.sharing.in_group());
    assert_eq!((a.members(), b.members()), (2, 2));
    // And what happens afterwards, both ways.
    a.favorite(1, "tvg:a");
    b.favorite(1, "tvg:b");
    eventually("both favorites are on both", || {
        a.has(1, Kind::Favorite, "tvg:b") && b.has(1, Kind::Favorite, "tvg:a")
    });
    let status = a.sharing.status().unwrap();
    assert_eq!(status.devices.len(), 1);
    assert_eq!(status.devices[0].name, "device 2");
    eventually("nothing is pending", || {
        let status = a.sharing.status().unwrap();
        status.devices[0].connected && !status.pending
    });
}

#[test]
fn a_wrong_code_joins_nothing_and_five_end_it() {
    let (a, b) = (device(1), device(2));
    a.list(1, "casa");
    let code = a.sharing.show_code().unwrap();
    let wrong = if code == "00000000" {
        "11111111"
    } else {
        "00000000"
    };
    for _ in 0..ATTEMPTS {
        b.sharing.join(a.address(), wrong);
        let err = b.event(|e| match e {
            Event::JoinFailed(err) => Some(err),
            Event::Joined => panic!("joined with a wrong code"),
            _ => None,
        });
        assert!(matches!(err, Error::WrongCode), "{err}");
    }
    assert!(!b.has(1, Kind::List, ""));
    assert!(b.secrets.get(SecretId::Identity).unwrap().is_none());
    // Now not even the right one.
    b.sharing.join(a.address(), &code);
    b.event(|e| matches!(e, Event::JoinFailed(_)).then_some(()));
    assert_eq!(a.members(), 1);
}

#[test]
fn a_connection_that_is_cut_counts_as_an_attempt() {
    let (a, b) = (device(1), device(2));
    let code = a.sharing.show_code().unwrap();
    for _ in 0..ATTEMPTS {
        drop(raw(a.address(), b'J'));
    }
    std::thread::sleep(Duration::from_millis(500));
    b.sharing.join(a.address(), &code);
    b.event(|e| match e {
        Event::JoinFailed(_) => Some(()),
        Event::Joined => panic!("the code should be gone"),
        _ => None,
    });
}

#[test]
fn a_code_is_used_once() {
    let (a, b, c) = (device(1), device(2), device(3));
    let code = a.sharing.show_code().unwrap();
    b.sharing.join(a.address(), &code);
    b.event(|e| matches!(e, Event::Joined).then_some(()));
    a.event(|e| matches!(e, Event::CodeUsed).then_some(()));
    c.sharing.join(a.address(), &code);
    c.event(|e| matches!(e, Event::JoinFailed(_)).then_some(()));
    assert_eq!(a.members(), 2);
}

#[test]
fn a_device_in_a_group_cannot_join_another() {
    let (a, b, c) = (device(1), device(2), device(3));
    join(&a, &b);
    let code = c.sharing.show_code().unwrap();
    b.sharing.join(c.address(), &code);
    let err = b.event(|e| match e {
        Event::JoinFailed(err) => Some(err),
        _ => None,
    });
    assert!(matches!(err, Error::AlreadyInGroup));
}
