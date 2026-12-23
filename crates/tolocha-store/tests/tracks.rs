//! Remembered tracks (specification 003, FR-029, FR-030; migration 0002).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use tolocha_core::identity::ChannelKey;
use tolocha_core::model::{PlaylistName, RefreshPolicy, Timestamp};
use tolocha_core::ports::{PlaylistDraft, Store, StoredSource};
use tolocha_core::tracks::{SubtitleChoice, TrackChoice, TrackRef};
use tolocha_store::db::{Db, SCHEMA_VERSION};
use tolocha_store::store::SqliteStore;

fn choice() -> TrackChoice {
    TrackChoice {
        audio: Some(TrackRef {
            language: Some("eng".into()),
            title: None,
            ordinal: 2,
        }),
        subtitles: Some(SubtitleChoice::Off),
    }
}

fn draft() -> PlaylistDraft {
    PlaylistDraft {
        id: None,
        name: PlaylistName::new("Lista").unwrap(),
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

#[test]
fn choices_round_trip_and_leave_with_their_playlist() {
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let id = store.upsert_playlist(&draft()).unwrap();
    let uno = key("name:uno");
    assert_eq!(
        store.track_choice(id, &uno).unwrap(),
        TrackChoice::default()
    );

    store.set_track_choice(id, &uno, &choice()).unwrap();
    assert_eq!(store.track_choice(id, &uno).unwrap(), choice());
    let subtitled = TrackChoice {
        audio: None,
        subtitles: Some(SubtitleChoice::Track(TrackRef {
            language: None,
            title: Some("Fácil".into()),
            ordinal: 1,
        })),
    };
    store.set_track_choice(id, &uno, &subtitled).unwrap();
    assert_eq!(store.track_choice(id, &uno).unwrap(), subtitled);
    let other = key("name:dos");
    assert_eq!(
        store.track_choice(id, &other).unwrap(),
        TrackChoice::default()
    );

    // A refresh updates the playlist; the choices stay.
    let mut again = draft();
    again.id = Some(id);
    store.upsert_playlist(&again).unwrap();
    assert_eq!(store.track_choice(id, &uno).unwrap(), subtitled);

    store.delete_playlist(id).unwrap();
    assert_eq!(
        store.track_choice(id, &uno).unwrap(),
        TrackChoice::default()
    );
}

#[test]
fn migrating_keeps_what_was_there() {
    let dir = common::temp_dir();
    let path = dir.join("tolocha.sqlite");
    let db = Db::open(&path).unwrap();
    db.call(|c| {
        c.execute_batch(
            "DROP TABLE track_choices; DROP TABLE video_progress; DELETE FROM schema_version WHERE version > 1; \
             INSERT INTO settings (key, value) VALUES ('kept', 'yes');",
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
    let db = Db::open(&path).unwrap();
    let (version, kept): (i64, String) = db
        .call(|c| {
            Ok((
                c.query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))?,
                c.query_row("SELECT value FROM settings WHERE key = 'kept'", [], |r| {
                    r.get(0)
                })?,
            ))
        })
        .unwrap();
    assert_eq!((version, kept.as_str()), (SCHEMA_VERSION, "yes"));
}
