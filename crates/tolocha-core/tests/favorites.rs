//! T087 — Favorites (FR-028, FR-029, FR-035; data-model.md Favorite.key, Favorite.position,
//! Favorite.last_known_name, Favorite.state).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::favorites::{FavoriteState, Favorites};
use tolocha_core::identity::ChannelKey;
use tolocha_core::model::{Favorite, PlaylistId};
use tolocha_core::snapshot::PlaylistSnapshot;

const LIST: &str = "#EXTM3U
#EXTINF:-1 group-title=\"G\",Uno HD
http://e/1
#EXTINF:-1 group-title=\"G\",Dos
http://e/2
#EXTINF:-1 group-title=\"G\",Tres
http://e/3
";

fn snapshot(list: &str) -> PlaylistSnapshot {
    tolocha_core::m3u::parse(list.as_bytes()).unwrap()
}

fn key(s: &PlaylistSnapshot, name: &str) -> ChannelKey {
    s.channels
        .iter()
        .find(|c| c.name == name)
        .unwrap()
        .key
        .clone()
}

fn keys(f: &Favorites) -> Vec<String> {
    f.items().iter().map(|f| f.key.to_string()).collect()
}

fn positions(f: &Favorites) -> Vec<u32> {
    f.items().iter().map(|f| f.position).collect()
}

#[test]
fn toggle_adds_at_the_end_and_removes() {
    let s = snapshot(LIST);
    let mut f = Favorites::new(PlaylistId(1), Vec::new());
    assert!(f.toggle(key(&s, "Dos"), "Dos"));
    assert!(f.toggle(key(&s, "Uno HD"), "Uno HD"));
    assert_eq!(keys(&f), ["name:dos", "name:uno"]);
    assert!(f.contains(&key(&s, "Dos")));
    assert!(!f.toggle(key(&s, "Dos"), "Dos"), "second toggle removes");
    assert_eq!(keys(&f), ["name:uno"]);
    assert_eq!(positions(&f), [0], "positions stay compact");
    assert_eq!(f.items()[0].playlist_id, PlaylistId(1));
}

#[test]
fn unique_per_playlist_and_compacted_on_load() {
    let stored = vec![
        Favorite {
            playlist_id: PlaylistId(1),
            key: "name:tres".parse().unwrap(),
            position: 7,
            last_known_name: "Tres".into(),
        },
        Favorite {
            playlist_id: PlaylistId(1),
            key: "name:uno".parse().unwrap(),
            position: 2,
            last_known_name: "Uno".into(),
        },
        Favorite {
            playlist_id: PlaylistId(1),
            key: "name:uno".parse().unwrap(),
            position: 9,
            last_known_name: "Uno".into(),
        },
    ];
    let f = Favorites::new(PlaylistId(1), stored);
    assert_eq!(keys(&f), ["name:uno", "name:tres"]);
    assert_eq!(positions(&f), [0, 1]);
}

#[test]
fn reordering_keeps_positions_compact() {
    let s = snapshot(LIST);
    let mut f = Favorites::new(PlaylistId(1), Vec::new());
    for name in ["Uno HD", "Dos", "Tres"] {
        f.toggle(key(&s, name), name);
    }
    assert!(f.move_item(2, 0));
    assert_eq!(keys(&f), ["name:tres", "name:uno", "name:dos"]);
    assert!(f.move_item(0, 1));
    assert_eq!(keys(&f), ["name:uno", "name:tres", "name:dos"]);
    assert!(!f.move_item(0, 5), "out of range");
    assert!(!f.move_item(1, 1), "no change");
    assert_eq!(positions(&f), [0, 1, 2]);
    f.reorder(&["name:dos".parse().unwrap(), "name:uno".parse().unwrap()]);
    assert_eq!(
        keys(&f),
        ["name:dos", "name:uno", "name:tres"],
        "unlisted keys keep their order at the end"
    );
}

#[test]
fn not_available_and_recovery() {
    let s = snapshot(LIST);
    let mut f = Favorites::new(PlaylistId(1), Vec::new());
    f.toggle(key(&s, "Dos"), "Dos");
    f.toggle(key(&s, "Tres"), "Tres");

    let without_dos =
        snapshot("#EXTM3U\n#EXTINF:-1,Tres\nhttp://e/3\n#EXTINF:-1,Uno\nhttp://e/1\n");
    let states = f.resolve(&without_dos);
    assert_eq!(states[0], FavoriteState::NotAvailable);
    assert_eq!(
        f.items()[0].last_known_name,
        "Dos",
        "kept for the 'No disponible' row"
    );
    assert!(matches!(states[1], FavoriteState::Available(_)));

    // The channel comes back: available again, same position.
    let states = f.resolve(&s);
    assert!(
        matches!(states[0], FavoriteState::Available(i) if s.channels[i as usize].name == "Dos")
    );
    assert!(f.remove(&key(&s, "Dos")));
    assert_eq!(keys(&f), ["name:tres"]);
}

#[test]
fn refreshing_names_updates_last_known_name() {
    let s = snapshot(LIST);
    let mut f = Favorites::new(PlaylistId(1), Vec::new());
    f.toggle(key(&s, "Uno HD"), "Uno HD");
    let renamed = snapshot("#EXTM3U\n#EXTINF:-1,UNO FHD\nhttp://e/x\n");
    assert!(f.refresh_names(&renamed));
    assert_eq!(f.items()[0].last_known_name, "UNO FHD");
    assert!(!f.refresh_names(&renamed));
}
