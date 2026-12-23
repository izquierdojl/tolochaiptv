//! Specification 005, contracts/sync-protocol.md "Anuncio".
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_sync::discovery::{Announcement, Kind};

#[test]
fn an_announcement_is_only_recognised_by_its_group() {
    let sent = Announcement::member(&[1; 32], 47853).unwrap();
    let packet = sent.encode();
    assert_eq!(packet.len(), 40, "no name");
    let heard = Announcement::decode(&packet).unwrap();
    assert!(heard.from_group(&[1; 32]));
    assert!(!heard.from_group(&[2; 32]));
    assert_eq!(heard.port, 47853);
    assert_ne!(
        packet,
        Announcement::member(&[1; 32], 47853).unwrap().encode(),
        "it cannot be followed from one to the next"
    );
}

#[test]
fn the_name_only_travels_while_joining() {
    let name = "Salón ".repeat(30);
    let packet = Announcement::joining(&name, 5).unwrap().encode();
    assert!(packet.len() <= 40 + 64);
    let heard = Announcement::decode(&packet).unwrap();
    assert!(matches!(&heard.kind, Kind::Joining(n) if name.starts_with(n.as_str())));
    assert!(!heard.from_group(&[0; 32]));
}

#[test]
fn what_is_not_an_announcement_is_ignored() {
    let good = Announcement::member(&[1; 32], 1).unwrap().encode();
    let mut other_version = good.clone();
    other_version[4] = 2;
    let mut other_kind = good.clone();
    other_kind[5] = 9;
    let mut named_member = good.clone();
    named_member.push(b'x');
    for packet in [
        Vec::new(),
        b"hello".to_vec(),
        good[..39].to_vec(),
        other_version,
        other_kind,
        named_member,
        vec![0; 200],
    ] {
        assert!(Announcement::decode(&packet).is_none());
    }
}
