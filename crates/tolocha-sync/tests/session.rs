//! Specification 005, block B: sessions between members (R-65, FR-021, FR-027…FR-032,
//! SC-008).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use common::{device, eventually, join, raw, temp_file};
use tolocha_core::ports::{ChangeLog, SharedFile};
use tolocha_core::sync::item::{Kind, ListUid};
use tolocha_sync::Problem;
use tolocha_sync::channel::{Keys, open};
use tolocha_sync::wire::{ByeReason, Message, PROTOCOL};

#[test]
fn five_devices_end_up_alike() {
    let devices: Vec<_> = (1..=5).map(device).collect();
    for new in &devices[1..] {
        join(&devices[0], new);
    }
    for (n, d) in devices.iter().enumerate() {
        d.favorite(9, &format!("tvg:{n}"));
    }
    eventually("every favorite is on every device", || {
        devices
            .iter()
            .all(|d| (0..5).all(|n| d.has(9, Kind::Favorite, &format!("tvg:{n}"))))
    });
    assert!(devices.iter().all(|d| d.members() == 5));
}

#[test]
fn a_hundred_changes_on_three_devices_all_arrive() {
    let devices: Vec<_> = (1..=3).map(device).collect();
    join(&devices[0], &devices[1]);
    join(&devices[0], &devices[2]);
    // The others are away for part of them.
    devices[2].sharing.stop();
    for n in 0..100 {
        devices[n % 3].favorite(9, &format!("tvg:{n}"));
    }
    devices[2].sharing.start();
    eventually("all of them everywhere", || {
        devices
            .iter()
            .all(|d| (0..100).all(|n| d.has(9, Kind::Favorite, &format!("tvg:{n}"))))
    });
    // And no echo keeps going round.
    std::thread::sleep(std::time::Duration::from_secs(3));
    let before: Vec<_> = devices
        .iter()
        .map(|d| d.changes.last_seq().unwrap())
        .collect();
    std::thread::sleep(std::time::Duration::from_secs(3));
    let after: Vec<_> = devices
        .iter()
        .map(|d| d.changes.last_seq().unwrap())
        .collect();
    assert_eq!(before, after);
}

#[test]
fn a_kind_of_a_later_version_is_kept_and_passed_on() {
    let (a, b) = (device(1), device(2));
    join(&a, &b);
    let kind = Kind::from("something_new".to_owned());
    a.write(9, kind.clone(), "k", serde_json::json!({"x": 1}));
    eventually("it arrives", || b.has(9, kind.clone(), "k"));
}

#[test]
fn the_file_of_a_list_is_asked_for_and_kept() {
    let (a, b) = (device(1), device(2));
    let content = vec![b'x'; 300_000];
    let hash = tolocha_core::sync::value::to_hex(blake3::hash(&content).as_bytes());
    a.changes.add_file(&hash, temp_file(&content));
    b.changes.want_file(SharedFile {
        list: ListUid([4; 16]),
        hash,
    });
    join(&a, &b);
    eventually("the content arrives", || {
        !b.changes.stored_files().is_empty()
    });
    assert_eq!(b.changes.stored_files(), vec![(ListUid([4; 16]), content)]);
}

#[test]
fn a_removed_device_stops_sharing_and_keeps_its_data() {
    let (a, b, c) = (device(1), device(2), device(3));
    a.list(1, "casa");
    join(&a, &b);
    join(&a, &c);
    eventually("the new one knows all", || b.members() == 3);
    a.sharing.remove(b.id()).unwrap();
    eventually("it leaves", || !b.sharing.in_group());
    assert_eq!(b.sharing.status().unwrap().problem, Some(Problem::Removed));
    assert!(b.has(1, Kind::List, ""));
    eventually("the third knows", || c.members() == 2);
    a.favorite(1, "tvg:after");
    eventually("the others go on", || c.has(1, Kind::Favorite, "tvg:after"));
    assert!(!b.has(1, Kind::Favorite, "tvg:after"));
}

#[test]
fn leaving_tells_the_others_and_it_can_come_back() {
    let (a, b) = (device(1), device(2));
    a.list(1, "casa");
    join(&a, &b);
    eventually("they are talking", || {
        a.sharing
            .status()
            .unwrap()
            .devices
            .iter()
            .any(|d| d.connected)
    });
    b.sharing.leave().unwrap();
    assert!(!b.sharing.in_group());
    assert_eq!(b.sharing.status().unwrap().problem, None);
    assert!(b.has(1, Kind::List, ""));
    eventually("the other knows", || a.members() == 1);
    b.favorite(1, "tvg:meanwhile");
    join(&a, &b);
    eventually("what it did arrives", || {
        a.has(1, Kind::Favorite, "tvg:meanwhile")
    });
    assert!(b.sharing.in_group(), "it stays");
    assert_eq!(a.members(), 2);
}

/// A connection with keys nobody knows, speaking the protocol by hand.
fn stranger(to: std::net::SocketAddr, protocol: u16) -> ByeReason {
    let keys = Keys::generate().unwrap();
    let (mut tx, mut rx, _) = open(raw(to, b'S'), true, &keys, None).unwrap();
    tx.send(&Message::Hello {
        protocol,
        version: "9".into(),
        name: "x".into(),
        platform: "x".into(),
        device: "ab".repeat(16),
        port: 0,
    })
    .unwrap();
    assert!(matches!(rx.message().unwrap(), Message::Hello { .. }));
    match rx.message().unwrap() {
        Message::Bye { reason } => reason,
        other => panic!("{other:?}"),
    }
}

#[test]
fn strangers_and_other_versions_get_nothing() {
    let (a, b) = (device(1), device(2));
    join(&a, &b);
    assert_eq!(stranger(a.address(), PROTOCOL), ByeReason::NotAMember);
    assert_eq!(stranger(a.address(), PROTOCOL + 1), ByeReason::Incompatible);
    eventually("it says so", || {
        a.sharing.status().unwrap().problem == Some(Problem::Incompatible)
    });
}

#[test]
fn nothing_listens_after_stopping() {
    let (a, b) = (device(1), device(2));
    join(&a, &b);
    let address = a.address();
    a.sharing.stop();
    assert_eq!(a.sharing.address(), None);
    eventually("the port is closed", || {
        std::net::TcpStream::connect(address).is_err()
    });
}

/// Only a member may say that a device is out of the group.
#[test]
fn a_stranger_cannot_take_a_device_out_of_its_group() {
    let (a, b) = (device(1), device(2));
    join(&a, &b);
    let keys = Keys::generate().unwrap();
    let (mut tx, mut rx, _) = open(raw(a.address(), b'S'), true, &keys, None).unwrap();
    tx.send(&Message::Bye {
        reason: ByeReason::Removed,
    })
    .unwrap();
    // Until it hangs up.
    while rx.message().is_ok() {}
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(a.sharing.in_group());
    assert_eq!(a.sharing.status().unwrap().problem, None);
}

/// Both send a large file at the same time without waiting for each other, and changes still
/// get through.
#[test]
fn two_large_files_cross() {
    let (a, b) = (device(1), device(2));
    let content = |byte: u8| vec![byte; 40_000_000];
    let hash = |c: &[u8]| tolocha_core::sync::value::to_hex(blake3::hash(c).as_bytes());
    for (from, to, byte) in [(&a, &b, b'a'), (&b, &a, b'b')] {
        let content = content(byte);
        let hash = hash(&content);
        from.changes.add_file(&hash, temp_file(&content));
        to.changes.want_file(SharedFile {
            list: ListUid([byte; 16]),
            hash,
        });
    }
    join(&a, &b);
    a.favorite(9, "tvg:meanwhile");
    eventually("the change arrives", || {
        b.has(9, Kind::Favorite, "tvg:meanwhile")
    });
    let until = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while a.changes.stored_files().is_empty() || b.changes.stored_files().is_empty() {
        assert!(std::time::Instant::now() < until, "the files did not cross");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(a.changes.stored_files()[0].1, content(b'b'));
    assert_eq!(b.changes.stored_files()[0].1, content(b'a'));
}

#[test]
fn one_that_left_is_not_looked_for() {
    let (a, b) = (device(1), device(2));
    join(&a, &b);
    eventually("they are talking", || {
        let devices = a.sharing.status().unwrap().devices;
        devices.iter().any(|d| d.connected)
    });
    b.sharing.leave().unwrap();
    eventually("forgotten", || a.changes.peers().unwrap().is_empty());
}

// User story 10: closing and starting without losing the last change.

const LIMIT: Duration = Duration::from_secs(2);

fn connected(a: &common::Device) -> bool {
    let devices = a.sharing.status().unwrap().devices;
    devices.iter().any(|d| d.connected)
}

#[test]
fn the_last_change_is_there_when_it_closes() {
    let (a, b) = (device(1), device(2));
    join(&a, &b);
    for n in 0..20 {
        eventually("they are talking", || connected(&a) && connected(&b));
        let key = format!("tvg:{n}");
        a.favorite(9, &key);
        a.sharing.close(LIMIT);
        assert!(b.has(9, Kind::Favorite, &key), "{key} was lost");
        a.sharing.start();
    }
}

#[test]
fn with_nobody_in_contact_it_closes_at_once() {
    let (a, b) = (device(1), device(2));
    join(&a, &b);
    b.sharing.close(LIMIT);
    eventually("it is alone", || !connected(&a));
    a.favorite(9, "tvg:1");
    let start = Instant::now();
    a.sharing.close(LIMIT);
    assert!(start.elapsed() < Duration::from_millis(300));
}

#[test]
fn starting_waits_for_what_the_others_have() {
    let (a, b) = (device(1), device(2));
    join(&a, &b);
    eventually("they are talking", || connected(&a) && connected(&b));
    b.sharing.close(LIMIT);
    a.favorite(9, "tvg:new");
    b.sharing.start();
    assert!(b.sharing.catch_up(LIMIT * 5));
    assert!(b.has(9, Kind::Favorite, "tvg:new"));

    // And with nothing new, it is known soon.
    b.sharing.close(LIMIT);
    b.sharing.start();
    assert!(b.sharing.catch_up(LIMIT * 5));
}

#[test]
fn starting_does_not_wait_for_a_device_that_is_off() {
    let (a, b) = (device(1), device(2));
    join(&a, &b);
    eventually("they are talking", || connected(&a) && connected(&b));
    a.sharing.close(LIMIT);
    b.sharing.close(LIMIT);
    b.sharing.start();
    let start = Instant::now();
    assert!(b.sharing.catch_up(LIMIT * 5));
    assert!(start.elapsed() < Duration::from_secs(2));
}
