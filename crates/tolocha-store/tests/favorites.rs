//! T089 / T095 — favorites and history persistence (data-model.md Favorite, HistoryEntry).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::history::HISTORY_LIMIT;
use tolocha_core::identity::ChannelKey;
use tolocha_core::model::{Favorite, PlaylistId, PlaylistName, RefreshPolicy, Timestamp};
use tolocha_core::ports::{PlaylistDraft, Store, StoredSource};
use tolocha_store::store::SqliteStore;

mod common;

fn playlist(store: &SqliteStore, name: &str) -> PlaylistId {
    store
        .upsert_playlist(&PlaylistDraft {
            id: None,
            name: PlaylistName::new(name).unwrap(),
            source: StoredSource::File {
                path: format!("/tmp/{name}.m3u").into(),
            },
            user_agent: None,
            referrer: None,
            refresh: RefreshPolicy::OnStartup,
            last_used_at: Timestamp(0),
            guide_mode: Default::default(),
            guide_custom: None,
        })
        .unwrap()
}

fn key(s: &str) -> ChannelKey {
    s.parse().unwrap()
}

fn fav(id: PlaylistId, k: &str, position: u32) -> Favorite {
    Favorite {
        playlist_id: id,
        key: key(k),
        position,
        last_known_name: k.to_uppercase(),
    }
}

#[test]
fn favorites_round_trip_in_order_and_per_playlist() {
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let (a, b) = (playlist(&store, "A"), playlist(&store, "B"));
    store
        .set_favorites(a, &[fav(a, "name:dos", 1), fav(a, "id:uno.es", 0)])
        .unwrap();
    store.set_favorites(b, &[fav(b, "name:tres", 0)]).unwrap();

    let got = store.favorites(a).unwrap();
    assert_eq!(got, vec![fav(a, "id:uno.es", 0), fav(a, "name:dos", 1)]);
    assert_eq!(store.favorites(b).unwrap(), vec![fav(b, "name:tres", 0)]);

    // Replacing the list replaces the order (FR-029) and removals persist.
    store.set_favorites(a, &[fav(a, "name:dos", 0)]).unwrap();
    assert_eq!(store.favorites(a).unwrap(), vec![fav(a, "name:dos", 0)]);
}

#[test]
fn tie_broken_keys_round_trip() {
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let a = playlist(&store, "A");
    store
        .set_favorites(a, &[fav(a, "name:dazn 1#deportes#2", 0)])
        .unwrap();
    assert_eq!(
        store.favorites(a).unwrap()[0].key,
        key("name:dazn 1#deportes#2")
    );
}

#[test]
fn history_is_most_recent_first_unique_and_bounded() {
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let (a, b) = (playlist(&store, "A"), playlist(&store, "B"));
    store
        .record_play(a, &key("name:a"), "A", Timestamp(1))
        .unwrap();
    store
        .record_play(a, &key("name:b"), "B", Timestamp(2))
        .unwrap();
    store
        .record_play(a, &key("name:a"), "A", Timestamp(3))
        .unwrap();
    store
        .record_play(b, &key("name:x"), "X", Timestamp(4))
        .unwrap();
    let names: Vec<_> = store
        .history(a)
        .unwrap()
        .into_iter()
        .map(|e| e.last_known_name)
        .collect();
    assert_eq!(names, ["A", "B"]);

    for i in 0..60 {
        store
            .record_play(a, &key(&format!("name:c{i}")), "C", Timestamp(10 + i))
            .unwrap();
    }
    let history = store.history(a).unwrap();
    assert_eq!(history.len(), HISTORY_LIMIT);
    assert_eq!(history[0].key, key("name:c59"));

    store.clear_history(a).unwrap();
    assert!(store.history(a).unwrap().is_empty());
    assert_eq!(
        store.history(b).unwrap().len(),
        1,
        "other playlists untouched"
    );
}
