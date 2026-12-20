//! T095 — History (FR-030, FR-031, FR-032; data-model.md HistoryEntry.key,
//! HistoryEntry.played_at, HistoryEntry.last_known_name).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::history::{HISTORY_LIMIT, History};
use tolocha_core::identity::ChannelKey;
use tolocha_core::model::{HistoryEntry, PlaylistId, Timestamp};

fn k(s: &str) -> ChannelKey {
    format!("name:{s}").parse().unwrap()
}

fn names(h: &History) -> Vec<&str> {
    h.entries()
        .iter()
        .map(|e| e.last_known_name.as_str())
        .collect()
}

#[test]
fn most_recent_first_without_duplicates() {
    let mut h = History::new(PlaylistId(1), Vec::new());
    h.record(k("a"), "A", Timestamp(1));
    h.record(k("b"), "B", Timestamp(2));
    h.record(k("a"), "A", Timestamp(3));
    assert_eq!(names(&h), ["A", "B"]);
    assert_eq!(h.entries()[0].played_at, Timestamp(3));
    assert_eq!(h.last().unwrap().key, k("a"));
}

#[test]
fn keeps_at_most_fifty() {
    let mut h = History::new(PlaylistId(1), Vec::new());
    for i in 0..60 {
        h.record(k(&format!("c{i}")), &format!("C{i}"), Timestamp(i));
    }
    assert_eq!(h.entries().len(), HISTORY_LIMIT);
    assert_eq!(h.entries()[0].last_known_name, "C59");
    assert_eq!(
        h.entries()[HISTORY_LIMIT - 1].last_known_name,
        "C10",
        "oldest evicted"
    );
}

#[test]
fn loads_sorted_and_deduplicated_and_clears() {
    let entry = |key: &str, at| HistoryEntry {
        playlist_id: PlaylistId(1),
        key: k(key),
        played_at: Timestamp(at),
        last_known_name: key.to_uppercase(),
    };
    let mut h = History::new(
        PlaylistId(1),
        vec![entry("a", 1), entry("b", 5), entry("a", 3)],
    );
    assert_eq!(names(&h), ["B", "A"]);
    assert_eq!(h.entries()[1].played_at, Timestamp(3));
    h.clear();
    assert!(h.entries().is_empty());
    assert!(h.last().is_none());
}
