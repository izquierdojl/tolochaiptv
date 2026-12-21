//! Shared helpers for core tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::model::{Channel, LoadOutcome};
use tolocha_core::snapshot::PlaylistSnapshot;

pub fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

pub fn parse_fixture(name: &str) -> PlaylistSnapshot {
    tolocha_core::m3u::parse(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

pub fn counts(s: &PlaylistSnapshot) -> (u32, u32, u32) {
    match s.report {
        LoadOutcome::Ok {
            channels,
            skipped,
            duplicates,
        } => (channels, skipped, duplicates),
        LoadOutcome::Failed { .. } => panic!("unexpected failure"),
    }
}

pub fn names(s: &PlaylistSnapshot) -> Vec<&str> {
    s.channels.iter().map(|c| c.name.as_str()).collect()
}

pub fn by_name<'a>(s: &'a PlaylistSnapshot, name: &str) -> &'a Channel {
    s.channels
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no channel {name}"))
}

pub fn group_of<'a>(s: &'a PlaylistSnapshot, c: &Channel) -> &'a str {
    &s.groups[c.group as usize].name
}
