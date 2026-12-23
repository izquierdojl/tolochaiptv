//! T025 — opening the database, pragmas and migrations.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_store::db::{Db, SCHEMA_VERSION};

fn temp_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tolocha-db-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn opens_with_wal_and_foreign_keys() {
    let dir = temp_dir();
    let db = Db::open(&dir.join("t.sqlite")).unwrap();
    let (mode, fk): (String, i64) = db
        .call(|c| {
            let mode = c.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
            let fk = c.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
            Ok((mode, fk))
        })
        .unwrap();
    assert_eq!(mode.to_lowercase(), "wal");
    assert_eq!(fk, 1);
}

#[test]
fn migrations_are_applied_once_and_idempotent() {
    let dir = temp_dir();
    let path = dir.join("t.sqlite");
    for _ in 0..3 {
        let db = Db::open(&path).unwrap();
        let version: i64 = db
            .call(|c| c.query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0)))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        let tables: i64 = db
            .call(|c| {
                c.query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN \
                     ('playlists','favorites','history','hidden_groups','logo_cache','settings')",
                    [],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_eq!(tables, 6);
    }
}

#[test]
fn calls_from_many_threads_are_serialized() {
    let dir = temp_dir();
    let db = Db::open(&dir.join("t.sqlite")).unwrap();
    db.call(|c| c.execute_batch("CREATE TABLE n(x INTEGER)"))
        .unwrap();
    std::thread::scope(|s| {
        for i in 0..8 {
            let db = db.clone();
            s.spawn(move || {
                for j in 0..25 {
                    db.call(move |c| c.execute("INSERT INTO n VALUES (?1)", [i * 100 + j]))
                        .unwrap();
                }
            });
        }
    });
    let count: i64 = db
        .call(|c| c.query_row("SELECT COUNT(*) FROM n", [], |r| r.get(0)))
        .unwrap();
    assert_eq!(count, 200);
}

/// Specification 005: the database of 0.4.0 is copied once before it is changed, and the copy
/// goes away after 30 days.
#[test]
fn a_copy_of_the_old_database_is_kept_for_a_while() {
    use std::time::{Duration, SystemTime};
    use tolocha_store::db::BACKUP_NAME;

    let dir = temp_dir();
    let path = dir.join("tolocha.sqlite");
    let backup = dir.join(BACKUP_NAME);
    Db::open(&path).unwrap();
    assert!(!backup.exists(), "nothing to copy in a new database");

    // A database as 0.4.0 left it.
    let old = dir.join("old");
    std::fs::create_dir_all(&old).unwrap();
    let path = old.join("tolocha.sqlite");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE schema_version (version INTEGER NOT NULL)")
            .unwrap();
        for (version, sql) in [
            (1, include_str!("../src/migrations/0001_init.sql")),
            (2, include_str!("../src/migrations/0002_track_choices.sql")),
            (3, include_str!("../src/migrations/0003_video_progress.sql")),
        ] {
            conn.execute_batch(sql).unwrap();
            conn.execute("INSERT INTO schema_version VALUES (?1)", [version])
                .unwrap();
        }
        conn.execute(
            "INSERT INTO playlists (name, name_key, source_kind, refresh_policy, last_used_at) \
             VALUES ('Uno', 'uno', 'file', 'never', 0)",
            [],
        )
        .unwrap();
    }
    let backup = old.join(BACKUP_NAME);
    drop(Db::open(&path).unwrap());
    let version = |file: &std::path::Path| {
        rusqlite::Connection::open(file)
            .unwrap()
            .query_row("SELECT MAX(version) FROM schema_version", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
    };
    assert_eq!(version(&backup), 3);
    assert_eq!(version(&path), SCHEMA_VERSION);
    let mode: String = rusqlite::Connection::open(&path)
        .unwrap()
        .query_row("SELECT guide_mode FROM playlists", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "ask");
    // 0005: every list gets its identifier and the oldest mark, so any later change wins.
    let (uid, ms): (i64, i64) = rusqlite::Connection::open(&path)
        .unwrap()
        .query_row(
            "SELECT length(p.uid), i.ms FROM playlists p JOIN sync_items i \
             ON i.list_uid = p.uid AND i.kind = 'list'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((uid, ms), (16, 0));

    // Kept at 29 days, deleted at 31.
    let age = |days: u64| {
        std::fs::File::options()
            .write(true)
            .open(&backup)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(days * 86_400))
            .unwrap();
    };
    age(29);
    drop(Db::open(&path).unwrap());
    assert!(backup.exists());
    age(31);
    drop(Db::open(&path).unwrap());
    assert!(!backup.exists());
}
