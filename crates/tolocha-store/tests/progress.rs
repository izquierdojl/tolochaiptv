//! Where films and episodes were left (specification 004; migration 0003; research.md R-50).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use tolocha_core::identity::ChannelKey;
use tolocha_core::model::{PlaylistId, PlaylistName, RefreshPolicy, Timestamp};
use tolocha_core::ports::{PlaylistDraft, Store, StoredSource};
use tolocha_core::progress::{PROGRESS_LIMIT, Progress, ProgressState};
use tolocha_store::db::{Db, SCHEMA_VERSION};
use tolocha_store::store::SqliteStore;

const WAIT: Duration = Duration::from_secs(20);

fn draft(name: &str) -> PlaylistDraft {
    PlaylistDraft {
        id: None,
        name: PlaylistName::new(name).unwrap(),
        source: StoredSource::File {
            path: "/tmp/lista.m3u".into(),
        },
        user_agent: None,
        referrer: None,
        refresh: RefreshPolicy::OnStartup,
        last_used_at: Timestamp(0),
        guide_mode: Default::default(),
        guide_custom: None,
    }
}

fn key(s: &str) -> ChannelKey {
    s.parse().unwrap()
}

fn progress(name: &str, position_ms: i64) -> Progress {
    Progress {
        key: key(&format!("name:{name}")),
        position_ms,
        duration_ms: Some(600_000),
        state: ProgressState::Partial,
    }
}

fn open(dir: &std::path::Path) -> (SqliteStore, PlaylistId) {
    let store = SqliteStore::open(dir, None).unwrap();
    let id = store.upsert_playlist(&draft("Lista")).unwrap();
    (store, id)
}

fn all(store: &SqliteStore, id: PlaylistId) -> Vec<Progress> {
    let mut rows = store.progress(id).unwrap();
    rows.sort_by_key(|p| p.key.to_string());
    rows
}

#[test]
fn progress_round_trips_and_leaves_with_its_playlist() {
    let dir = common::temp_dir();
    let (store, id) = open(&dir);
    assert!(all(&store, id).is_empty());
    let marked = Progress {
        duration_ms: None,
        position_ms: 0,
        state: ProgressState::Watched,
        ..progress("b", 0)
    };
    store.save_progress(id, &progress("a", 1_000)).unwrap();
    store.save_progress(id, &marked).unwrap();
    store.save_progress(id, &progress("a", 2_000)).unwrap();
    assert_eq!(all(&store, id), [progress("a", 2_000), marked.clone()]);

    // A refresh updates the playlist; the progress stays.
    let mut again = draft("Lista");
    again.id = Some(id);
    store.upsert_playlist(&again).unwrap();
    assert_eq!(all(&store, id).len(), 2);

    store.delete_progress(id, &key("name:a")).unwrap();
    assert_eq!(all(&store, id), [marked]);

    let other = store.upsert_playlist(&draft("Otra")).unwrap();
    store.save_progress(other, &progress("a", 5)).unwrap();
    store.clear_progress(id).unwrap();
    assert!(all(&store, id).is_empty());
    assert_eq!(all(&store, other).len(), 1);
    store.delete_playlist(other).unwrap();
    assert!(all(&store, other).is_empty());
}

#[test]
fn only_the_latest_are_kept() {
    let (store, id) = open(&common::temp_dir());
    for n in 0..PROGRESS_LIMIT + 3 {
        store
            .save_progress(id, &progress(&n.to_string(), 1))
            .unwrap();
    }
    // Saving again makes it recent.
    store.save_progress(id, &progress("3", 2)).unwrap();
    store.save_progress(id, &progress("last", 1)).unwrap();
    let rows = all(&store, id);
    assert_eq!(rows.len(), PROGRESS_LIMIT);
    let has = |n: &str| rows.iter().any(|p| p.key == key(&format!("name:{n}")));
    assert!(has("3") && has("last") && !has("4"));
}

#[test]
fn the_migration_keeps_what_there_was() {
    let dir = common::temp_dir();
    let (store, id) = open(&dir);
    let db_path = dir.join("tolocha.sqlite");
    store
        .record_play(id, &key("name:uno"), "Uno", Timestamp(1))
        .unwrap();
    drop(store);
    let db = Db::open(&db_path).unwrap();
    db.call(|c| {
        c.execute_batch(
            "DROP TABLE video_progress; DELETE FROM schema_version WHERE version > 2;",
        )?;
        // What later versions added to the playlists.
        for column in [
            "guide_mode",
            "guide_url",
            "guide_redacted",
            "guide_has_secret",
            "guide_declared_url",
            "guide_declared_redacted",
            "guide_declared_has_secret",
            "guide_success_at",
            "guide_outcome",
            "guide_attempted_at",
            "guide_attempts",
        ] {
            c.execute_batch(&format!("ALTER TABLE playlists DROP COLUMN {column}"))?;
        }
        c.execute_batch("DROP INDEX playlists_uid; DROP TABLE sync_items; DROP TABLE sync_peers")?;
        for column in [
            "uid",
            "origin_device",
            "origin_hash",
            "horizon_ms",
            "horizon_n",
            "horizon_device",
        ] {
            c.execute_batch(&format!("ALTER TABLE playlists DROP COLUMN {column}"))?;
        }
        Ok(())
    })
    .unwrap();
    drop(db);
    let store = SqliteStore::open(&dir, None).unwrap();
    assert_eq!(SCHEMA_VERSION, 5);
    assert_eq!(store.history(id).unwrap().len(), 1);
    store.save_progress(id, &progress("a", 1)).unwrap();
    assert_eq!(all(&store, id).len(), 1);
}

#[test]
fn writes_do_not_wait_and_flush_does_up_to_a_limit() {
    let dir = common::temp_dir();
    let (store, id) = open(&dir);
    // Another connection holds the database, as a slow disk would.
    let blocker = Db::open(&dir.join("tolocha.sqlite")).unwrap();
    blocker
        .call(|c| c.execute_batch("BEGIN IMMEDIATE"))
        .unwrap();
    let started = std::time::Instant::now();
    store.save_progress(id, &progress("a", 1)).unwrap();
    store.save_progress(id, &progress("a", 2)).unwrap();
    store.delete_progress(id, &key("name:b")).unwrap();
    assert!(started.elapsed() < Duration::from_millis(200));
    assert!(!store.flush(Duration::from_millis(100)), "still busy");
    blocker.call(|c| c.execute_batch("COMMIT")).unwrap();
    assert!(store.flush(WAIT));
    assert_eq!(all(&store, id), [progress("a", 2)], "in order");
}
