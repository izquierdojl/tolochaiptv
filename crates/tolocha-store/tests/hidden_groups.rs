//! T105 — hidden groups persistence (data-model.md HiddenGroup.playlist_id,
//! HiddenGroup.group_norm).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::model::{PlaylistId, PlaylistName, RefreshPolicy, Timestamp};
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
            refresh: RefreshPolicy::Never,
            last_used_at: Timestamp(0),
            guide_mode: Default::default(),
            guide_custom: None,
        })
        .unwrap()
}

#[test]
fn hide_show_per_playlist_including_ungrouped() {
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let (a, b) = (playlist(&store, "A"), playlist(&store, "B"));
    store.set_group_hidden(a, "deportes hd", true).unwrap();
    store.set_group_hidden(a, "deportes hd", true).unwrap();
    store.set_group_hidden(a, "", true).unwrap();
    assert_eq!(
        store.hidden_groups(a).unwrap(),
        ["deportes hd".to_owned(), String::new()].into()
    );
    assert!(store.hidden_groups(b).unwrap().is_empty());
    store.set_group_hidden(a, "deportes hd", false).unwrap();
    assert_eq!(store.hidden_groups(a).unwrap(), [String::new()].into());
    store.delete_playlist(a).unwrap();
    assert!(store.hidden_groups(a).unwrap().is_empty());
}
