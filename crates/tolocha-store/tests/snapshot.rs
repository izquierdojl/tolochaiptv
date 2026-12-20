//! T045 — snapshot cache: round-trip, header/version/digest rejection, atomic write (R-07).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::model::PlaylistId;
use tolocha_core::ports::Store;
use tolocha_store::snapshot::{FORMAT_VERSION, decode, encode};
use tolocha_store::store::SqliteStore;

mod common;

fn sample() -> tolocha_core::snapshot::PlaylistSnapshot {
    tolocha_core::m3u::parse(
        b"#EXTM3U\n#EXTINF:-1 tvg-id=\"a\" group-title=\"G\",Uno HD\nhttp://s/1?token=t\n#EXTINF:-1,Dos\nrtmp://s/2\n",
    )
    .unwrap()
}

#[test]
fn encode_decode_round_trip() {
    let s = sample();
    assert_eq!(decode(&encode(&s).unwrap()).unwrap(), s);
}

#[test]
fn corrupt_or_foreign_data_is_rejected() {
    let bytes = encode(&sample()).unwrap();
    assert!(decode(b"").is_none());
    assert!(decode(&bytes[..bytes.len() - 1]).is_none(), "truncated");
    let mut bad_magic = bytes.clone();
    bad_magic[0] = b'X';
    assert!(decode(&bad_magic).is_none());
    let mut bad_version = bytes.clone();
    bad_version[4] = (FORMAT_VERSION + 1) as u8;
    assert!(decode(&bad_version).is_none());
    let mut bad_payload = bytes.clone();
    let last = bad_payload.len() - 1;
    bad_payload[last] ^= 0xFF;
    assert!(decode(&bad_payload).is_none(), "digest mismatch");
}

#[test]
fn store_saves_atomically_and_discards_corrupt_files() {
    let dir = common::temp_dir();
    let store = SqliteStore::open(&dir, None).unwrap();
    let id = PlaylistId(3);
    assert_eq!(store.load_snapshot(id).unwrap(), None);
    store.save_snapshot(id, &sample()).unwrap();
    assert_eq!(store.load_snapshot(id).unwrap(), Some(sample()));
    let files: Vec<_> = std::fs::read_dir(dir.join("snapshots"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(files, ["3.bin"], "no temporary file is left behind");

    std::fs::write(dir.join("snapshots/3.bin"), b"TOLO garbage").unwrap();
    assert_eq!(
        store.load_snapshot(id).unwrap(),
        None,
        "corrupt cache means re-parse"
    );
}
