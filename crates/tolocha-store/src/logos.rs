//! [`LogoCache`] on disk (FR-013; data-model.md LogoCacheEntry; research.md R-19 and R-20).
//!
//! Files hold the original bytes, never decoded here. Only the BLAKE3 hash of the URL is kept,
//! because logo URLs may carry credentials. The file extension is taken from the content: the
//! UI toolkit chooses the decoder by extension.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::{OptionalExtension, params};
use tolocha_core::ports::{Clock, LogoCache, LogoLookup, StoreError};

use crate::db::Db;

/// Largest logo kept; a bigger one is rejected and counts as failed.
pub const MAX_LOGO_BYTES: usize = 512 * 1024;
/// Default size of the whole cache.
pub const DEFAULT_LIMIT_BYTES: u64 = 64 * 1024 * 1024;
/// A failed logo is not requested again before this time passes.
const RETRY_AFTER_MILLIS: i64 = 24 * 60 * 60 * 1000;

const DIR: &str = "logos";

pub struct FsLogoCache {
    db: Db,
    root: PathBuf,
    clock: Arc<dyn Clock>,
    limit: u64,
}

impl std::fmt::Debug for FsLogoCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FsLogoCache").finish_non_exhaustive()
    }
}

impl FsLogoCache {
    pub(crate) fn new(
        db: Db,
        root: &Path,
        clock: Arc<dyn Clock>,
        limit: u64,
    ) -> Result<Self, StoreError> {
        std::fs::create_dir_all(root.join(DIR)).map_err(io_err)?;
        Ok(Self {
            db,
            root: root.to_owned(),
            clock,
            limit,
        })
    }

    fn save(&self, hash: blake3::Hash, bytes: &[u8]) -> Result<PathBuf, StoreError> {
        let extension = extension_of(bytes).ok_or_else(|| StoreError::Io("not an image".into()))?;
        let file = format!("{DIR}/{}.{extension}", hash.to_hex());
        let path = self.root.join(&file);
        // Written aside and renamed, so a reader never sees half a file.
        let partial = path.with_extension("part");
        std::fs::write(&partial, bytes).map_err(io_err)?;
        std::fs::rename(&partial, &path).map_err(io_err)?;
        let size = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
        let now = self.clock.now().as_millis();
        let key = hash.as_bytes().to_vec();
        self.db
            .call(move |conn| {
                conn.execute(
                    "INSERT OR REPLACE INTO logo_cache
                     (url_hash, file, size_bytes, last_used_at, status, failed_at)
                     VALUES (?1, ?2, ?3, ?4, 'ok', NULL)",
                    params![key, file, size, now],
                )
            })
            .map_err(|e| StoreError::Io(e.to_string()))?;
        self.evict(hash)?;
        Ok(path)
    }

    /// Removes the least recently used logos until the cache fits, keeping `newest`.
    fn evict(&self, newest: blake3::Hash) -> Result<(), StoreError> {
        let limit = i64::try_from(self.limit).unwrap_or(i64::MAX);
        let newest = newest.as_bytes().to_vec();
        let removed = self
            .db
            .call(move |conn| {
                let mut total: i64 = conn.query_row(
                    "SELECT COALESCE(SUM(size_bytes), 0) FROM logo_cache",
                    [],
                    |r| r.get(0),
                )?;
                let mut removed = Vec::new();
                if total <= limit {
                    return Ok(removed);
                }
                let tx = conn.transaction()?;
                {
                    let mut oldest = tx.prepare(
                        "SELECT url_hash, file, size_bytes FROM logo_cache
                         WHERE status = 'ok' AND url_hash <> ?1
                         ORDER BY last_used_at, rowid",
                    )?;
                    let mut rows = oldest.query(params![newest])?;
                    let mut victims: Vec<Vec<u8>> = Vec::new();
                    while total > limit {
                        let Some(row) = rows.next()? else { break };
                        victims.push(row.get(0)?);
                        removed.push(row.get::<_, String>(1)?);
                        total -= row.get::<_, i64>(2)?;
                    }
                    drop(rows);
                    for hash in victims {
                        tx.execute("DELETE FROM logo_cache WHERE url_hash = ?1", params![hash])?;
                    }
                }
                tx.commit()?;
                Ok(removed)
            })
            .map_err(|e| StoreError::Io(e.to_string()))?;
        for file in removed {
            let _ = std::fs::remove_file(self.root.join(file));
        }
        Ok(())
    }
}

impl LogoCache for FsLogoCache {
    fn get(&self, logo_url: &str) -> LogoLookup {
        let key = blake3::hash(logo_url.as_bytes()).as_bytes().to_vec();
        let now = self.clock.now().as_millis();
        let root = self.root.clone();
        self.db
            .call(move |conn| {
                let row: Option<(String, String, Option<i64>)> = conn
                    .query_row(
                        "SELECT file, status, failed_at FROM logo_cache WHERE url_hash = ?1",
                        params![key],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()?;
                Ok(match row {
                    Some((file, status, _)) if status == "ok" => {
                        let path = root.join(file);
                        if path.is_file() {
                            conn.execute(
                                "UPDATE logo_cache SET last_used_at = ?2 WHERE url_hash = ?1",
                                params![key, now],
                            )?;
                            LogoLookup::Hit(path)
                        } else {
                            LogoLookup::Miss
                        }
                    }
                    Some((_, _, Some(failed_at)))
                        if now.saturating_sub(failed_at) < RETRY_AFTER_MILLIS =>
                    {
                        LogoLookup::RecentlyFailed
                    }
                    _ => LogoLookup::Miss,
                })
            })
            .unwrap_or(LogoLookup::Miss)
    }

    fn store(&self, logo_url: &str, bytes: &[u8]) -> Result<PathBuf, StoreError> {
        if bytes.len() > MAX_LOGO_BYTES {
            self.mark_failed(logo_url);
            return Err(StoreError::Io("logo too large".into()));
        }
        let saved = self.save(blake3::hash(logo_url.as_bytes()), bytes);
        if saved.is_err() {
            self.mark_failed(logo_url);
        }
        saved
    }

    fn mark_failed(&self, logo_url: &str) {
        let key = blake3::hash(logo_url.as_bytes()).as_bytes().to_vec();
        let now = self.clock.now().as_millis();
        // Losing this only means the logo is requested again.
        let _ = self.db.call(move |conn| {
            conn.execute(
                "INSERT OR REPLACE INTO logo_cache
                 (url_hash, file, size_bytes, last_used_at, status, failed_at)
                 VALUES (?1, '', 0, ?2, 'failed', ?2)",
                params![key, now],
            )
        });
    }
}

/// The formats the interface can decode, recognised by their first bytes.
fn extension_of(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else {
        None
    }
}

fn io_err(err: std::io::Error) -> StoreError {
    StoreError::Io(err.kind().to_string())
}
