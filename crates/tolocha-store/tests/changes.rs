//! Specification 005, R-64 and R-65: every change is stamped and two stores end up alike.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;

use tolocha_core::identity::ChannelKey;
use tolocha_core::model::{
    Favorite, GuideMode, PlaylistId, PlaylistName, RefreshPolicy, Timestamp,
};
use tolocha_core::ports::{
    ChangeLog, PlaylistDraft, SecretBackend, SecretId, SecretStore, Store, StoredSource,
};
use tolocha_core::progress::{Progress, ProgressState};
use tolocha_core::redact::SecretUrl;
use tolocha_core::sync::item::{Item, Kind};
use tolocha_core::testing::MemSecretStore;
use tolocha_store::changes::SqliteChanges;
use tolocha_store::store::SqliteStore;

struct Device {
    store: SqliteStore,
    secrets: Arc<MemSecretStore>,
    changes: SqliteChanges,
}

fn device() -> Device {
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let secrets = Arc::new(MemSecretStore::new(SecretBackend::System));
    let changes = SqliteChanges::new(store.clone(), secrets.clone());
    Device {
        store,
        secrets,
        changes,
    }
}

fn add(device: &Device, name: &str, url: &str) -> PlaylistId {
    let url = SecretUrl::new(url.to_owned());
    let has_secret = url.has_credentials();
    let id = device
        .store
        .upsert_playlist(&PlaylistDraft {
            id: None,
            name: PlaylistName::new(name).unwrap(),
            source: StoredSource::Url {
                redacted: url.redacted(),
                url: (!has_secret).then(|| url.clone()),
                has_secret,
            },
            user_agent: None,
            referrer: None,
            refresh: RefreshPolicy::Daily,
            last_used_at: Timestamp(1),
            guide_mode: GuideMode::Off,
            guide_custom: None,
        })
        .unwrap();
    if has_secret {
        device.secrets.put(SecretId::Playlist(id), &url).unwrap();
    }
    id
}

fn key(text: &str) -> ChannelKey {
    text.parse().unwrap()
}

fn fav(id: PlaylistId, k: &str, position: u32) -> Favorite {
    Favorite {
        playlist_id: id,
        key: key(k),
        position,
        last_known_name: k.to_uppercase(),
    }
}

fn items(device: &Device) -> Vec<Item> {
    device.changes.state().unwrap().into_items()
}

/// Everything from one device to the other.
fn send(from: &Device, to: &Device) -> tolocha_core::ports::Changed {
    let (items, _) = from.changes.changes_since(0, usize::MAX).unwrap();
    to.changes.apply(items).unwrap()
}

#[test]
fn each_write_is_stamped_and_numbered() {
    let d = device();
    let id = add(&d, "Uno", "http://a.test/list");
    let (first, until) = d.changes.changes_since(0, 100).unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].kind, Kind::List);
    assert_eq!(first[0].stamp.device, d.changes.device().unwrap());

    d.store
        .set_favorites(id, &[fav(id, "id:a", 0), fav(id, "id:b", 1)])
        .unwrap();
    let (next, until) = d.changes.changes_since(until, 100).unwrap();
    let kinds: Vec<_> = next.iter().map(|i| i.kind.clone()).collect();
    assert_eq!(kinds, [Kind::Favorite, Kind::Favorite, Kind::FavoriteOrder]);
    assert!(next[0].stamp < next[1].stamp);

    // Removing one is a deletion; touching nothing is nothing.
    d.store.set_favorites(id, &[fav(id, "id:b", 0)]).unwrap();
    let (next, until) = d.changes.changes_since(until, 100).unwrap();
    assert!(next.iter().any(|i| i.key == "id:a" && i.deleted));
    d.store.set_favorites(id, &[fav(id, "id:b", 0)]).unwrap();
    d.store.touch_used(id, Timestamp(9)).unwrap();
    assert!(d.changes.changes_since(until, 100).unwrap().0.is_empty());

    d.store.set_group_hidden(id, "cine", true).unwrap();
    d.store
        .record_play(id, &key("id:a"), "A", Timestamp(5))
        .unwrap();
    let (next, until) = d.changes.changes_since(until, 1).unwrap();
    assert_eq!(next.len(), 1, "in blocks");
    let (rest, _) = d.changes.changes_since(until, 100).unwrap();
    assert_eq!(rest.len(), 1);
}

#[test]
fn another_device_gets_the_same_data() {
    let (a, b) = (device(), device());
    let id = add(&a, "Uno", "http://user:pass@a.test/list");
    a.store
        .set_favorites(id, &[fav(id, "id:b", 0), fav(id, "id:a", 1)])
        .unwrap();
    a.store.set_group_hidden(id, "cine", true).unwrap();
    a.store
        .record_play(id, &key("id:a"), "A", Timestamp(5))
        .unwrap();
    a.store
        .save_progress(
            id,
            &Progress {
                key: key("name:film"),
                position_ms: 4_000,
                duration_ms: Some(9_000),
                state: ProgressState::Partial,
            },
        )
        .unwrap();

    let changed = send(&a, &b);
    let new = b.store.playlists().unwrap().remove(0);
    assert!(changed.lists.contains(&new.id));
    assert!(changed.favorites.contains(&new.id));
    assert_eq!(new.name.as_str(), "Uno");
    let StoredSource::Url {
        url, has_secret, ..
    } = &new.source
    else {
        panic!("a URL list");
    };
    assert!(url.is_none() && *has_secret, "never in the database");
    assert_eq!(
        b.secrets
            .get(SecretId::Playlist(new.id))
            .unwrap()
            .unwrap()
            .expose(),
        "http://user:pass@a.test/list"
    );
    let keys: Vec<_> = b
        .store
        .favorites(new.id)
        .unwrap()
        .iter()
        .map(|f| f.key.to_string())
        .collect();
    assert_eq!(keys, ["id:b", "id:a"]);
    assert!(b.store.hidden_groups(new.id).unwrap().contains("cine"));
    assert_eq!(b.store.history(new.id).unwrap().len(), 1);
    assert_eq!(b.store.progress(new.id).unwrap()[0].position_ms, 4_000);
    assert_eq!(items(&a), items(&b));
    assert!(send(&a, &b).is_empty(), "no echoes");
    assert!(send(&b, &a).is_empty());

    // Deletions travel too.
    b.store.set_favorites(new.id, &[]).unwrap();
    b.store.set_group_hidden(new.id, "cine", false).unwrap();
    b.store.clear_history(new.id).unwrap();
    send(&b, &a);
    assert!(a.store.favorites(id).unwrap().is_empty());
    assert!(a.store.hidden_groups(id).unwrap().is_empty());
    assert!(a.store.history(id).unwrap().is_empty());
    assert!(a.store.progress(id).unwrap().is_empty());

    a.store.delete_playlist(id).unwrap();
    let changed = send(&a, &b);
    assert!(changed.removed.contains(&new.id));
    assert!(b.store.playlists().unwrap().is_empty());
    assert_eq!(b.secrets.get(SecretId::Playlist(new.id)).unwrap(), None);
}

#[test]
fn two_lists_with_one_name_keep_both() {
    let (a, b) = (device(), device());
    add(&a, "Casa", "http://a.test/1");
    add(&b, "Casa", "http://a.test/2");
    send(&a, &b);
    send(&b, &a);
    send(&a, &b);
    let names = |d: &Device| {
        let mut names: Vec<_> = d
            .store
            .playlists()
            .unwrap()
            .iter()
            .map(|p| p.name.as_str().to_owned())
            .collect();
        names.sort();
        names
    };
    assert_eq!(names(&a), ["Casa", "Casa (2)"]);
    assert_eq!(names(&a), names(&b));
}

#[test]
fn what_a_limit_drops_does_not_come_back() {
    let d = device();
    let id = add(&d, "Uno", "http://a.test/1");
    let old = {
        d.store
            .record_play(id, &key("id:0"), "0", Timestamp(0))
            .unwrap();
        items(&d)
            .into_iter()
            .find(|i| i.kind == Kind::History)
            .unwrap()
    };
    for n in 1..=50 {
        d.store
            .record_play(id, &key(&format!("id:{n}")), "x", Timestamp(n))
            .unwrap();
    }
    assert_eq!(d.store.history(id).unwrap().len(), 50);
    assert!(
        items(&d).iter().all(|i| !i.deleted),
        "a limit is not a deletion"
    );
    assert!(d.changes.apply(vec![old]).unwrap().is_empty());
    assert_eq!(d.store.history(id).unwrap().len(), 50);
}

#[test]
fn secrets_left_by_a_write_cut_short_are_removed_at_the_next_start() {
    let d = device();
    let kept = add(&d, "Casa", "http://user:pass@tv.example/list.m3u");
    let orphan = SecretId::Playlist(PlaylistId(kept.0 + 1));
    let url = SecretUrl::new("http://user:pass@tv.example/otra.m3u".to_owned());
    d.secrets.put(orphan, &url).unwrap();

    // Without the mark nothing is touched.
    d.changes.clean_orphan_secrets().unwrap();
    assert!(d.secrets.get(orphan).unwrap().is_some());

    let db = rusqlite::Connection::open(d.store.dir().join("tolocha.sqlite")).unwrap();
    db.execute(
        "INSERT INTO settings (key, value) VALUES ('import_pending', '1')",
        [],
    )
    .unwrap();
    d.changes.clean_orphan_secrets().unwrap();
    assert!(d.secrets.get(orphan).unwrap().is_none());
    assert!(d.secrets.get(SecretId::Playlist(kept)).unwrap().is_some());
}

#[test]
fn a_received_file_list_asks_for_its_content_and_does_not_mark_it() {
    let a = device();
    let dir = common::temp_dir();
    let path = dir.join("casa.m3u");
    let content = b"#EXTM3U\n#EXTINF:-1,Uno\nhttp://tv.example/1\n";
    std::fs::write(&path, content).unwrap();
    let hash = *blake3::hash(content).as_bytes();
    let id = a
        .store
        .upsert_playlist(&PlaylistDraft {
            id: None,
            name: PlaylistName::new("Casa").unwrap(),
            source: StoredSource::File { path: path.clone() },
            user_agent: None,
            referrer: None,
            refresh: RefreshPolicy::Daily,
            last_used_at: Timestamp(1),
            guide_mode: GuideMode::Off,
            guide_custom: None,
        })
        .unwrap();
    let report = tolocha_core::model::LoadOutcome::Ok {
        channels: 1,
        skipped: 0,
        duplicates: 0,
    };
    a.store
        .record_load(id, &report, Some(Timestamp(2)), Some(hash))
        .unwrap();

    let b = device();
    let (items, _) = a.changes.changes_since(0, usize::MAX).unwrap();
    b.changes.apply(items).unwrap();
    let wanted = b.changes.missing_files().unwrap();
    assert_eq!(wanted.len(), 1);
    let served = a.changes.file_path(&wanted[0].hash).unwrap().unwrap();
    assert_eq!(served, path);
    assert!(
        b.changes
            .store_file(wanted[0].list, b"other")
            .unwrap()
            .is_empty()
    );
    let changed = b.changes.store_file(wanted[0].list, content).unwrap();
    assert_eq!(changed.lists.len(), 1);
    assert!(b.changes.missing_files().unwrap().is_empty());

    // Loading it there does not look like a change of the list.
    let (_, before) = b.changes.changes_since(0, usize::MAX).unwrap();
    let there = b.store.playlists().unwrap()[0].id;
    b.store
        .record_load(there, &report, Some(Timestamp(3)), Some(hash))
        .unwrap();
    let (_, after) = b.changes.changes_since(0, usize::MAX).unwrap();
    assert_eq!(before, after);
    // And it can be passed on.
    assert!(b.changes.file_path(&wanted[0].hash).unwrap().is_some());
}

#[test]
fn choosing_another_file_makes_this_device_the_origin() {
    let a = device();
    let path = common::temp_dir().join("casa.m3u");
    std::fs::write(&path, b"#EXTM3U\n").unwrap();
    let mut draft = PlaylistDraft {
        id: None,
        name: PlaylistName::new("Casa").unwrap(),
        source: StoredSource::File { path },
        user_agent: None,
        referrer: None,
        refresh: RefreshPolicy::Daily,
        last_used_at: Timestamp(1),
        guide_mode: GuideMode::Off,
        guide_custom: None,
    };
    a.store.upsert_playlist(&draft).unwrap();
    let b = device();
    let (items, _) = a.changes.changes_since(0, usize::MAX).unwrap();
    b.changes.apply(items).unwrap();
    let row = b.store.playlists().unwrap().remove(0);
    draft.id = Some(row.id);

    // Editing anything else keeps where it came from.
    draft.source = row.source.clone();
    b.store.upsert_playlist(&draft).unwrap();
    let origin = |d: &Device| {
        let db = rusqlite::Connection::open(d.store.dir().join("tolocha.sqlite")).unwrap();
        db.query_row("SELECT origin_device FROM playlists", [], |r| {
            r.get::<_, Option<Vec<u8>>>(0)
        })
        .unwrap()
    };
    assert_eq!(origin(&b), Some(a.changes.device().unwrap().0.to_vec()));

    let other = common::temp_dir().join("otra.m3u");
    draft.source = StoredSource::File { path: other };
    b.store.upsert_playlist(&draft).unwrap();
    assert_eq!(origin(&b), None);
}

/// Numbers already seen by another device are not used again, whatever was deleted.
#[test]
fn a_deletion_is_always_new_to_the_others() {
    let a = device();
    let id = add(&a, "Casa", "http://tv.example/casa.m3u");
    for n in 0..5 {
        a.store
            .record_play(id, &key(&format!("id:{n}")), "x", Timestamp(n))
            .unwrap();
    }
    let (_, seen) = a.changes.changes_since(0, usize::MAX).unwrap();
    a.store.clear_history(id).unwrap();
    let (new, until) = a.changes.changes_since(seen, usize::MAX).unwrap();
    assert!(new.iter().any(|i| i.kind == Kind::HistoryClear), "{new:?}");
    a.store.delete_playlist(id).unwrap();
    let (new, _) = a.changes.changes_since(until, usize::MAX).unwrap();
    assert!(new.iter().any(|i| i.kind == Kind::List && i.deleted));
}

/// Joining gives lists another uid, but on this device they are the ones they were.
#[test]
fn joining_keeps_the_lists_of_this_device() {
    use tolocha_core::sync::clock::HybridClock;
    use tolocha_core::sync::merge::join_merge;

    let (a, b) = (device(), device());
    add(&a, "Casa", "http://u:p@tv.example/casa.m3u");
    let casa = add(&b, "Mi casa", "http://u:p@tv.example/casa.m3u");
    let path = common::temp_dir().join("pueblo.m3u");
    std::fs::write(&path, b"#EXTM3U\n").unwrap();
    let pueblo = b
        .store
        .upsert_playlist(&PlaylistDraft {
            id: None,
            name: PlaylistName::new("Pueblo").unwrap(),
            source: StoredSource::File { path: path.clone() },
            user_agent: None,
            referrer: None,
            refresh: RefreshPolicy::Daily,
            last_used_at: Timestamp(1),
            guide_mode: GuideMode::Off,
            guide_custom: None,
        })
        .unwrap();
    b.store
        .record_play(casa, &key("id:1"), "Uno", Timestamp(9))
        .unwrap();
    // The group knew the file list and deleted it.
    let (items, _) = b.changes.changes_since(0, usize::MAX).unwrap();
    let list = items
        .iter()
        .find(|i| i.kind == Kind::List && i.value["name"] == "Pueblo")
        .unwrap();
    a.changes.apply(vec![list.clone()]).unwrap();
    let there = a.changes.playlist_of(list.list).unwrap().unwrap();
    a.store.delete_playlist(there).unwrap();

    let mut clock = HybridClock::new(b.changes.device().unwrap());
    let joined = join_merge(
        b.changes.state().unwrap(),
        a.changes.state().unwrap(),
        &mut clock,
        1,
    );
    let changed = b.changes.replace(joined.clone()).unwrap();
    assert!(changed.removed.is_empty(), "{changed:?}");
    let mut ids: Vec<_> = b.store.playlists().unwrap().iter().map(|p| p.id).collect();
    ids.sort();
    assert_eq!(ids, [casa, pueblo]);
    assert_eq!(b.changes.state().unwrap(), joined);
    assert_eq!(b.store.history(casa).unwrap().len(), 1);
    assert!(b.secrets.get(SecretId::Playlist(casa)).unwrap().is_some());
    let source = |id| {
        let rows = b.store.playlists().unwrap();
        rows.into_iter().find(|p| p.id == id).unwrap().source
    };
    assert_eq!(source(pueblo), StoredSource::File { path });
}

#[test]
fn what_arrives_respects_the_limits() {
    use tolocha_core::progress::PROGRESS_LIMIT;

    let (a, b) = (device(), device());
    add(&a, "Casa", "http://tv.example/casa.m3u");
    let (items, _) = a.changes.changes_since(0, usize::MAX).unwrap();
    let list = items[0].clone();
    b.changes.apply(items).unwrap();
    let extra = 3;
    let many: Vec<Item> = (0..PROGRESS_LIMIT + extra)
        .map(|n| {
            let mut stamp = list.stamp;
            stamp.ms += 1 + n as u64;
            Item {
                list: list.list,
                kind: Kind::Progress,
                key: format!("id:{n}"),
                stamp,
                deleted: false,
                value: serde_json::json!({"position_ms": 61_000, "duration_ms": 600_000, "watched": false}),
            }
        })
        .collect();
    b.changes.apply(many.clone()).unwrap();
    let id = b.store.playlists().unwrap()[0].id;
    let kept = b.store.progress(id).unwrap();
    assert_eq!(kept.len(), PROGRESS_LIMIT);
    assert!(!kept.iter().any(|p| p.key == key("id:0")), "the oldest go");
    // Sent again, the forgotten ones do not come back.
    assert!(b.changes.apply(many).unwrap().is_empty());
}

/// An address that this device cannot read now is not deleted from the others.
#[test]
fn a_guide_address_without_its_secret_is_not_taken_from_the_others() {
    let a = device();
    let id = add(&a, "Casa", "http://tv.example/casa.m3u");
    let db = rusqlite::Connection::open(a.store.dir().join("tolocha.sqlite")).unwrap();
    db.execute(
        "UPDATE playlists SET guide_has_secret = 1 WHERE id = ?1",
        [id.0],
    )
    .unwrap();
    let list = items(&a).remove(0);
    assert_eq!(list.value["guide_url"], "");
}
