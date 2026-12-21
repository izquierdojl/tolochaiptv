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
