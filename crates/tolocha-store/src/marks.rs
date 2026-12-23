//! The stamp of every change, written in the same transaction as the change itself
//! (specification 005, data-model.md "Migración 0005").

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};
use tolocha_core::sync::clock::{DeviceId, HybridClock, Stamp};
use tolocha_core::sync::item::{Kind, ListUid};
use tolocha_core::sync::value::{from_hex, to_hex};

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The random identifier of this device, made the first time it is needed.
pub(crate) fn device(c: &Connection) -> rusqlite::Result<DeviceId> {
    let read = || {
        c.query_row(
            "SELECT value FROM settings WHERE key = 'device_id'",
            [],
            |r| r.get::<_, String>(0),
        )
        .optional()
    };
    if let Some(id) = read()?.as_deref().and_then(from_hex) {
        return Ok(DeviceId(id));
    }
    let id: [u8; 16] = c.query_row("SELECT randomblob(16)", [], |r| r.get(0))?;
    c.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES ('device_id', ?1)",
        [to_hex(&id)],
    )?;
    Ok(DeviceId(id))
}

/// A stamp later than every one stored.
fn next_stamp(c: &Connection) -> rusqlite::Result<Stamp> {
    let mut clock = HybridClock::new(device(c)?);
    let last = c
        .query_row(
            "SELECT ms, n FROM sync_items ORDER BY ms DESC, n DESC LIMIT 1",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, u32>(1)?)),
        )
        .optional()?;
    if let Some((ms, counter)) = last {
        clock.observe(Stamp {
            ms: u64::try_from(ms).unwrap_or(0),
            counter,
            device: clock.device(),
        });
    }
    Ok(clock.tick(now_ms()))
}

/// The row of one thing, with the next number of this device.
pub(crate) fn write(
    c: &Connection,
    list: ListUid,
    kind: &Kind,
    key: &str,
    stamp: Stamp,
    deleted: bool,
    value: Option<&str>,
) -> rusqlite::Result<()> {
    // Counted apart: the rows with the last numbers may be gone, and a number that another
    // device has already seen would never be sent to it again.
    c.execute(
        "INSERT INTO settings (key, value) \
         SELECT 'sync_seq', COALESCE(MAX(seq), 0) + 1 FROM sync_items WHERE true \
         ON CONFLICT (key) DO UPDATE SET \
         value = MAX(CAST(settings.value AS INTEGER) + 1, CAST(excluded.value AS INTEGER))",
        [],
    )?;
    c.execute(
        "INSERT OR REPLACE INTO sync_items \
         (list_uid, kind, key, ms, n, device, deleted, seq, value) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, \
         (SELECT CAST(value AS INTEGER) FROM settings WHERE key = 'sync_seq'), ?8)",
        params![
            list.0,
            kind.name(),
            key,
            i64::try_from(stamp.ms).unwrap_or(i64::MAX),
            stamp.counter,
            stamp.device.0,
            deleted,
            value,
        ],
    )?;
    Ok(())
}

pub(crate) fn uid(c: &Connection, playlist: i64) -> rusqlite::Result<Option<ListUid>> {
    c.query_row("SELECT uid FROM playlists WHERE id = ?1", [playlist], |r| {
        r.get::<_, Option<[u8; 16]>>(0)
    })
    .optional()
    .map(|uid| uid.flatten().map(ListUid))
}

/// Stamps a change made now to something of a playlist.
pub(crate) fn mark(
    c: &Connection,
    playlist: i64,
    kind: &Kind,
    key: &str,
    deleted: bool,
) -> rusqlite::Result<()> {
    let Some(list) = uid(c, playlist)? else {
        return Ok(());
    };
    let stamp = next_stamp(c)?;
    write(c, list, kind, key, stamp, deleted, None)
}

/// A list is gone, and with it the marks of everything it had.
pub(crate) fn mark_list_deleted(c: &Connection, list: ListUid) -> rusqlite::Result<()> {
    let stamp = next_stamp(c)?;
    c.execute("DELETE FROM sync_items WHERE list_uid = ?1", [list.0])?;
    write(c, list, &Kind::List, "", stamp, true, None)
}

/// "Clear history": one mark that makes everything older irrelevant.
pub(crate) fn mark_history_cleared(c: &Connection, playlist: i64) -> rusqlite::Result<()> {
    let Some(list) = uid(c, playlist)? else {
        return Ok(());
    };
    let stamp = next_stamp(c)?;
    c.execute(
        "DELETE FROM sync_items WHERE list_uid = ?1 AND kind IN ('history', 'progress')",
        [list.0],
    )?;
    write(c, list, &Kind::HistoryClear, "", stamp, false, None)
}

/// Rows dropped because of a limit: no deletion to spread, but what arrives below the newest
/// of them and is not known is to be ignored.
pub(crate) fn forget(
    c: &Connection,
    playlist: i64,
    kind: &Kind,
    key: &str,
) -> rusqlite::Result<()> {
    let Some(list) = uid(c, playlist)? else {
        return Ok(());
    };
    let stamp = c
        .query_row(
            "SELECT ms, n, device FROM sync_items WHERE list_uid = ?1 AND kind = ?2 AND key = ?3",
            params![list.0, kind.name(), key],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, u32>(1)?,
                    r.get::<_, [u8; 16]>(2)?,
                ))
            },
        )
        .optional()?;
    let Some((ms, n, device)) = stamp else {
        return Ok(());
    };
    c.execute(
        "DELETE FROM sync_items WHERE list_uid = ?1 AND kind = ?2 AND key = ?3",
        params![list.0, kind.name(), key],
    )?;
    c.execute(
        "UPDATE playlists SET horizon_ms = ?2, horizon_n = ?3, horizon_device = ?4 \
         WHERE id = ?1 AND (horizon_ms IS NULL OR (horizon_ms, horizon_n, horizon_device) < \
         (?2, ?3, ?4))",
        params![playlist, ms, n, device],
    )?;
    Ok(())
}
