//! SQLite connection owned by a single thread (research.md R-06). Every operation is sent to
//! that thread as a closure, so callers on any thread are serialized without locks.

use std::path::Path;
use std::sync::mpsc;
use std::thread;

use rusqlite::Connection;

/// Latest schema version known to this build.
pub const SCHEMA_VERSION: i64 = 5;

/// The database as 0.4.0 left it, copied before the first change (specification 005).
pub const BACKUP_NAME: &str = "tolocha.sqlite.before-0.5.0";
const BACKUP_DAYS: u64 = 30;
/// The first migration of 0.5.0.
const FIRST_OF_0_5: i64 = 4;

const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("migrations/0001_init.sql")),
    (2, include_str!("migrations/0002_track_choices.sql")),
    (3, include_str!("migrations/0003_video_progress.sql")),
    (4, include_str!("migrations/0004_guide.sql")),
    (5, include_str!("migrations/0005_sync.sql")),
];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sqlite(String),
    #[error("database thread is gone")]
    Closed,
}

impl From<rusqlite::Error> for DbError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Sqlite(err.to_string())
    }
}

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

/// Handle to the database thread. Cheap to clone; the thread ends when every handle is dropped.
#[derive(Debug, Clone)]
pub struct Db {
    jobs: mpsc::Sender<Job>,
}

impl Db {
    /// Opens (or creates) the database, sets the pragmas and applies pending migrations.
    pub fn open(path: &Path) -> Result<Self, DbError> {
        let path = path.to_owned();
        let (jobs, job_rx) = mpsc::channel::<Job>();
        let (ready_tx, ready_rx) = mpsc::channel();
        thread::Builder::new()
            .name("tolocha-db".into())
            .spawn(move || {
                let mut conn = match open_connection(&path) {
                    Ok(conn) => {
                        let _ = ready_tx.send(Ok(()));
                        conn
                    }
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                        return;
                    }
                };
                while let Ok(job) = job_rx.recv() {
                    job(&mut conn);
                }
            })
            .map_err(|e| DbError::Sqlite(e.to_string()))?;
        ready_rx.recv().map_err(|_| DbError::Closed)??;
        Ok(Self { jobs })
    }

    /// Queues `f` without waiting and makes it survive a power cut. A failure is logged on the
    /// database thread; `f` must not put addresses in its errors.
    pub fn post<F>(&self, f: F) -> Result<(), DbError>
    where
        F: FnOnce(&mut Connection) -> rusqlite::Result<()> + Send + 'static,
    {
        let job: Job = Box::new(move |conn| {
            let written = conn
                .execute_batch("PRAGMA synchronous = FULL")
                .and_then(|()| f(conn));
            if let Err(err) = written {
                log::warn!("database write failed: {err}");
            }
            if let Err(err) = conn.execute_batch("PRAGMA synchronous = NORMAL") {
                log::warn!("database not back to normal writes: {err}");
            }
        });
        self.jobs.send(job).map_err(|_| DbError::Closed)
    }

    /// Waits for everything queued so far, `limit` at most.
    pub fn flush(&self, limit: std::time::Duration) -> bool {
        let (done_tx, done_rx) = mpsc::channel();
        let job: Job = Box::new(move |_| {
            let _ = done_tx.send(());
        });
        self.jobs.send(job).is_ok() && done_rx.recv_timeout(limit).is_ok()
    }

    /// Runs `f` on the database thread and waits for its result.
    pub fn call<T, F>(&self, f: F) -> Result<T, DbError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    {
        let (reply_tx, reply_rx) = mpsc::channel();
        let job: Job = Box::new(move |conn| {
            let _ = reply_tx.send(f(conn));
        });
        self.jobs.send(job).map_err(|_| DbError::Closed)?;
        Ok(reply_rx.recv().map_err(|_| DbError::Closed)??)
    }
}

fn open_connection(path: &Path) -> Result<Connection, DbError> {
    let mut conn = Connection::open(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    let _mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    conn.execute_batch(
        "PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;
         PRAGMA foreign_keys = ON;",
    )?;
    migrate(&mut conn, path)?;
    drop_old_backup(path);
    Ok(conn)
}

/// Removes the copy once it is old enough.
fn drop_old_backup(path: &Path) {
    let backup = path.with_file_name(BACKUP_NAME);
    let age = std::fs::metadata(&backup)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| at.elapsed().ok());
    if age.is_some_and(|age| age.as_secs() > BACKUP_DAYS * 24 * 60 * 60)
        && let Err(err) = std::fs::remove_file(&backup)
    {
        log::warn!("old database copy not removed: {}", err.kind());
    }
}

fn migrate(conn: &mut Connection, path: &Path) -> Result<(), DbError> {
    conn.execute_batch("CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL)")?;
    let current: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_version",
        [],
        |r| r.get(0),
    )?;
    if (1..FIRST_OF_0_5).contains(&current) {
        // A consistent copy, whatever is still in the write-ahead log.
        let backup = path.with_file_name(BACKUP_NAME);
        let _ = std::fs::remove_file(&backup);
        conn.execute("VACUUM INTO ?1", [backup.to_string_lossy()])?;
    }
    for (version, sql) in MIGRATIONS.iter().filter(|(v, _)| *v > current) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.execute(
            "INSERT INTO schema_version (version) VALUES (?1)",
            [version],
        )?;
        tx.commit()?;
    }
    Ok(())
}
