//! [`ChangeLog`] over the database of [`SqliteStore`] (specification 005, R-64 and R-65;
//! data-model.md "Bloque B"). Addresses with credentials stay in the secret store.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tolocha_core::model::{PlaylistId, PlaylistName, Timestamp};
use tolocha_core::ports::{
    ChangeLog, Changed, Peer, SecretId, SecretStore, SharedFile, StoreError,
};
use tolocha_core::progress::PROGRESS_LIMIT;
use tolocha_core::redact::SecretUrl;
use tolocha_core::sync::clock::{DeviceId, HybridClock, Stamp};
use tolocha_core::sync::item::{Item, Kind, ListUid};
use tolocha_core::sync::merge::{Horizons, State, fresh_uid, merge, name_duplicates, source};
use tolocha_core::sync::value::{
    FavoriteValue, HistoryValue, ListValue, OrderValue, ProgressValue, SharedSource, TrackRefValue,
    TrackValue, from_hex, to_hex,
};

use crate::marks;
use crate::store::{HISTORY_LIMIT, SqliteStore};

/// The shared data of one store.
#[derive(Clone)]
pub struct SqliteChanges {
    store: SqliteStore,
    secrets: Arc<dyn SecretStore>,
}

impl std::fmt::Debug for SqliteChanges {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SqliteChanges").finish_non_exhaustive()
    }
}

/// An item as read from the database; `secret` says which address is missing from its value.
struct Read {
    item: Item,
    playlist: Option<PlaylistId>,
    secret_source: bool,
    secret_guide: bool,
}

fn json<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

fn parse<T: DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

fn stamp_of(ms: i64, counter: u32, device: [u8; 16]) -> Stamp {
    Stamp {
        ms: u64::try_from(ms).unwrap_or(0),
        counter,
        device: DeviceId(device),
    }
}

/// The value of a list, without the addresses kept in the secret store.
fn list_value(c: &Connection, id: i64) -> rusqlite::Result<Option<(Value, bool, bool)>> {
    let device = to_hex(&marks::device(c)?.0);
    c.query_row(
        "SELECT name, source_kind, source_url, has_secret, file_path, original_name, user_agent, \
         referrer, refresh_policy, guide_mode, guide_url, guide_has_secret, content_hash, \
         origin_device, origin_hash FROM playlists WHERE id = ?1",
        [id],
        |r| {
            let kind: String = r.get(1)?;
            let mut secret = false;
            let source = if kind == "url" {
                secret = r.get(3)?;
                SharedSource::Url {
                    url: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                }
            } else {
                let path: String = r.get::<_, Option<String>>(4)?.unwrap_or_default();
                let name = r.get::<_, Option<String>>(5)?.unwrap_or_else(|| {
                    std::path::Path::new(&path)
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                });
                let hash: Option<Vec<u8>> = r.get(12)?;
                let origin: Option<[u8; 16]> = r.get(13)?;
                // A received list is what its origin said, whether or not the content is here.
                let announced: Option<Vec<u8>> = r.get(14)?;
                let own = origin.is_none_or(|o| to_hex(&o) == device);
                let hash = if own { hash } else { announced.or(hash) };
                SharedSource::File {
                    name,
                    hash: hash.map_or_else(String::new, |h| to_hex(&h)),
                    size: std::fs::metadata(&path).map_or(0, |m| m.len()),
                    origin: origin.map_or_else(|| device.clone(), |o| to_hex(&o)),
                }
            };
            let value = ListValue {
                name: r.get(0)?,
                source,
                user_agent: r.get(6)?,
                referrer: r.get(7)?,
                refresh: r.get(8)?,
                guide_mode: r.get(9)?,
                guide_url: r.get(10)?,
            };
            Ok((json(&value), secret, r.get(11)?))
        },
    )
    .optional()
}

/// The value of an item of a playlist, from its table; `None` if it is not there.
fn table_value(
    c: &Connection,
    playlist: i64,
    kind: &Kind,
    key: &str,
) -> rusqlite::Result<Option<Value>> {
    match kind {
        Kind::Favorite => c
            .query_row(
                "SELECT last_known_name FROM favorites WHERE playlist_id = ?1 AND key = ?2",
                params![playlist, key],
                |r| Ok(json(&FavoriteValue { name: r.get(0)? })),
            )
            .optional(),
        Kind::FavoriteOrder => {
            let keys = c
                .prepare("SELECT key FROM favorites WHERE playlist_id = ?1 ORDER BY position")?
                .query_map([playlist], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(Some(json(&OrderValue { keys })))
        }
        Kind::HiddenGroup => Ok(Some(Value::Null)),
        Kind::History => c
            .query_row(
                "SELECT played_at, last_known_name FROM history WHERE playlist_id = ?1 AND key = ?2",
                params![playlist, key],
                |r| {
                    Ok(json(&HistoryValue {
                        played_at: r.get(0)?,
                        name: r.get(1)?,
                    }))
                },
            )
            .optional(),
        Kind::Progress => c
            .query_row(
                "SELECT position_ms, duration_ms, state FROM video_progress \
                 WHERE playlist_id = ?1 AND key = ?2",
                params![playlist, key],
                |r| {
                    Ok(json(&ProgressValue {
                        position_ms: r.get(0)?,
                        duration_ms: r.get(1)?,
                        watched: r.get::<_, String>(2)? == "watched",
                    }))
                },
            )
            .optional(),
        Kind::Track => c
            .query_row(
                "SELECT audio_lang, audio_title, audio_ordinal, sub_mode, sub_lang, sub_title, \
                 sub_ordinal FROM track_choices WHERE playlist_id = ?1 AND key = ?2",
                params![playlist, key],
                |r| {
                    let track = |lang: usize, title: usize, ordinal: usize| {
                        r.get::<_, Option<u32>>(ordinal)?
                            .map(|ordinal| {
                                Ok::<_, rusqlite::Error>(TrackRefValue {
                                    language: r.get(lang)?,
                                    title: r.get(title)?,
                                    ordinal,
                                })
                            })
                            .transpose()
                    };
                    Ok(json(&TrackValue {
                        audio: track(0, 1, 2)?,
                        subtitles_off: r.get::<_, Option<String>>(3)?.as_deref() == Some("off"),
                        subtitles: track(4, 5, 6)?,
                    }))
                },
            )
            .optional(),
        _ => Ok(None),
    }
}

/// The items with a number after `after`, lists first, and the number of the last one.
fn read_items(c: &Connection, after: u64, limit: usize) -> rusqlite::Result<(Vec<Read>, u64)> {
    let after = i64::try_from(after).unwrap_or(i64::MAX);
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    type Row = (
        [u8; 16],
        String,
        String,
        i64,
        u32,
        [u8; 16],
        bool,
        i64,
        Option<String>,
    );
    let rows: Vec<Row> = c
        .prepare(
            "SELECT list_uid, kind, key, ms, n, device, deleted, seq, value FROM sync_items \
             WHERE seq > ?1 ORDER BY seq LIMIT ?2",
        )?
        .query_map(params![after, limit], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let ids: HashMap<[u8; 16], i64> = c
        .prepare("SELECT uid, id FROM playlists")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut until = after;
    let mut out = Vec::with_capacity(rows.len());
    for (list, kind, key, ms, n, device, deleted, seq, stored) in rows {
        until = seq;
        let kind = Kind::from(kind);
        let playlist = ids.get(&list).copied();
        let mut read = Read {
            item: Item {
                list: ListUid(list),
                kind,
                key,
                stamp: stamp_of(ms, n, device),
                deleted,
                value: Value::Null,
            },
            playlist: playlist.map(PlaylistId),
            secret_source: false,
            secret_guide: false,
        };
        if !deleted {
            if let Some(text) = stored {
                read.item.value = serde_json::from_str(&text).unwrap_or(Value::Null);
            } else if read.item.kind == Kind::HistoryClear {
                // The mark says it all.
            } else {
                let Some(playlist) = playlist else { continue };
                if read.item.kind == Kind::List {
                    let Some((value, source, guide)) = list_value(c, playlist)? else {
                        continue;
                    };
                    read.item.value = value;
                    read.secret_source = source;
                    read.secret_guide = guide;
                } else {
                    let Some(value) = table_value(c, playlist, &read.item.kind, &read.item.key)?
                    else {
                        continue;
                    };
                    read.item.value = value;
                }
            }
        }
        out.push(read);
    }
    // Lists first: what follows belongs to them. Then favorites before their order.
    out.sort_by_key(|r| r.item.kind.clone());
    Ok((out, u64::try_from(until).unwrap_or(0)))
}

fn horizons(c: &Connection) -> rusqlite::Result<Horizons> {
    c.prepare(
        "SELECT uid, horizon_ms, horizon_n, horizon_device FROM playlists \
         WHERE horizon_ms IS NOT NULL",
    )?
    .query_map([], |r| {
        Ok((
            ListUid(r.get(0)?),
            stamp_of(r.get(1)?, r.get(2)?, r.get(3)?),
        ))
    })?
    .collect()
}

fn playlist_of(c: &Connection, uid: ListUid) -> rusqlite::Result<Option<i64>> {
    c.query_row("SELECT id FROM playlists WHERE uid = ?1", [uid.0], |r| {
        r.get(0)
    })
    .optional()
}

/// What writing left to do outside the transaction.
#[derive(Default)]
struct Outside {
    changed: Changed,
    secrets: Vec<(SecretId, SecretUrl)>,
    forget: Vec<SecretId>,
    removed_files: Vec<PlaylistId>,
}

/// Inserts or updates the playlist of a list item. An address with credentials is left out of
/// the database and returned to be kept apart.
fn write_list(
    tx: &Transaction<'_>,
    dir: &std::path::Path,
    item: &Item,
    out: &mut Outside,
) -> rusqlite::Result<()> {
    let Some(value) = parse::<ListValue>(&item.value) else {
        return Ok(());
    };
    let Ok(name) = PlaylistName::new(value.name.as_str()) else {
        return Ok(());
    };
    let existing = playlist_of(tx, item.list)?;
    let id = match existing {
        Some(id) => id,
        None => {
            // Placeholder name, unique, until the columns are written below.
            tx.execute(
                "INSERT INTO playlists (name, name_key, source_kind, refresh_policy, \
                 last_used_at, uid) VALUES (?1, ?1, 'url', 'never', 0, ?2)",
                params![to_hex(&item.list.0), item.list.0],
            )?;
            tx.last_insert_rowid()
        }
    };
    let pid = PlaylistId(id);
    // Another list may hold the name until it is renamed in this same transaction.
    let key = name.uniqueness_key();
    let taken: Option<i64> = tx
        .query_row(
            "SELECT id FROM playlists WHERE name_key = ?1 AND id <> ?2",
            params![key, id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(other) = taken {
        tx.execute(
            "UPDATE playlists SET name_key = name_key || ' ' || hex(uid) WHERE id = ?1",
            [other],
        )?;
    }
    tx.execute(
        "UPDATE playlists SET name = ?2, name_key = ?3, user_agent = ?4, referrer = ?5, \
         refresh_policy = ?6, guide_mode = ?7 WHERE id = ?1",
        params![
            id,
            name.as_str(),
            key,
            value.user_agent,
            value.referrer,
            if value.refresh.is_empty() {
                "daily"
            } else {
                &value.refresh
            },
            if value.guide_mode.is_empty() {
                "ask"
            } else {
                &value.guide_mode
            },
        ],
    )?;
    match &value.source {
        SharedSource::Url { url } => {
            let url = SecretUrl::new(url.clone());
            let secret = url.has_credentials();
            tx.execute(
                "UPDATE playlists SET source_kind = 'url', source_url = ?2, source_redacted = ?3, \
                 has_secret = ?4, file_path = NULL, original_name = NULL WHERE id = ?1",
                params![
                    id,
                    (!secret).then(|| url.expose().to_owned()),
                    url.redacted().as_str(),
                    secret
                ],
            )?;
            if secret {
                out.secrets.push((SecretId::Playlist(pid), url));
            } else if existing.is_some() {
                out.forget.push(SecretId::Playlist(pid));
            }
        }
        SharedSource::File {
            name, origin, hash, ..
        } => {
            let origin: Option<[u8; 16]> = from_hex(origin);
            let own = origin == Some(marks::device(tx)?.0);
            // A list of this device keeps its file.
            if !own || existing.is_none() {
                let stored = dir
                    .join("imported")
                    .join(format!("{}.m3u", to_hex(&item.list.0)));
                tx.execute(
                    "UPDATE playlists SET source_kind = 'imported', source_url = NULL, \
                     source_redacted = NULL, has_secret = 0, file_path = ?2, original_name = ?3, \
                     origin_device = ?4 WHERE id = ?1",
                    params![id, stored.to_string_lossy(), name, origin],
                )?;
                tx.execute(
                    "UPDATE playlists SET origin_hash = ?2 WHERE id = ?1",
                    params![id, from_hex::<32>(hash).map(|h| h.to_vec())],
                )?;
            }
        }
    }
    let guide = value.guide_url.map(SecretUrl::new);
    match guide {
        Some(url) => {
            let secret = url.has_credentials();
            // Empty: the address is a secret of the sender that did not travel.
            if !url.expose().is_empty() {
                tx.execute(
                    "UPDATE playlists SET guide_url = ?2, guide_redacted = ?3, \
                     guide_has_secret = ?4 WHERE id = ?1",
                    params![
                        id,
                        (!secret).then(|| url.expose().to_owned()),
                        url.redacted().as_str(),
                        secret
                    ],
                )?;
                if secret {
                    out.secrets.push((SecretId::Guide(pid), url));
                }
            }
        }
        None => {
            tx.execute(
                "UPDATE playlists SET guide_url = NULL, guide_redacted = NULL, \
                 guide_has_secret = 0 WHERE id = ?1",
                [id],
            )?;
            if existing.is_some() {
                out.forget.push(SecretId::Guide(pid));
            }
        }
    }
    out.changed.lists.insert(pid);
    Ok(())
}

/// Writes one changed item to its table.
fn write_table(
    tx: &Transaction<'_>,
    dir: &std::path::Path,
    item: &Item,
    out: &mut Outside,
) -> rusqlite::Result<()> {
    if item.kind == Kind::List {
        if item.deleted {
            if let Some(id) = playlist_of(tx, item.list)? {
                tx.execute("DELETE FROM playlists WHERE id = ?1", [id])?;
                let pid = PlaylistId(id);
                out.changed.removed.insert(pid);
                out.forget.extend(SecretId::of_playlist(pid));
                out.removed_files.push(pid);
            }
            return Ok(());
        }
        return write_list(tx, dir, item, out);
    }
    let Some(id) = playlist_of(tx, item.list)? else {
        return Ok(());
    };
    let pid = PlaylistId(id);
    let key = item.key.as_str();
    match item.kind {
        Kind::Favorite => {
            if item.deleted {
                tx.execute(
                    "DELETE FROM favorites WHERE playlist_id = ?1 AND key = ?2",
                    params![id, key],
                )?;
            } else if let Some(value) = parse::<FavoriteValue>(&item.value) {
                tx.execute(
                    "INSERT INTO favorites (playlist_id, key, position, last_known_name) \
                     VALUES (?1, ?2, (SELECT COALESCE(MAX(position), -1) + 1 FROM favorites \
                     WHERE playlist_id = ?1), ?3) ON CONFLICT (playlist_id, key) DO UPDATE SET \
                     last_known_name = excluded.last_known_name",
                    params![id, key, value.name],
                )?;
            }
            out.changed.favorites.insert(pid);
        }
        Kind::FavoriteOrder => {
            if let Some(order) = parse::<OrderValue>(&item.value) {
                let current: Vec<String> = tx
                    .prepare("SELECT key FROM favorites WHERE playlist_id = ?1 ORDER BY position")?
                    .query_map([id], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                // Those the order does not name go to the end, as they were.
                let mut sorted: Vec<&String> = current.iter().collect();
                sorted.sort_by_key(|k| {
                    order
                        .keys
                        .iter()
                        .position(|o| o == *k)
                        .unwrap_or(usize::MAX)
                });
                for (position, key) in sorted.iter().enumerate() {
                    tx.execute(
                        "UPDATE favorites SET position = ?3 WHERE playlist_id = ?1 AND key = ?2",
                        params![id, key, u32::try_from(position).unwrap_or(u32::MAX)],
                    )?;
                }
                out.changed.favorites.insert(pid);
            }
        }
        Kind::HiddenGroup => {
            let sql = if item.deleted {
                "DELETE FROM hidden_groups WHERE playlist_id = ?1 AND group_norm = ?2"
            } else {
                "INSERT OR IGNORE INTO hidden_groups (playlist_id, group_norm) VALUES (?1, ?2)"
            };
            tx.execute(sql, params![id, key])?;
            out.changed.hidden_groups.insert(pid);
        }
        Kind::History => {
            if item.deleted {
                tx.execute(
                    "DELETE FROM history WHERE playlist_id = ?1 AND key = ?2",
                    params![id, key],
                )?;
            } else if let Some(value) = parse::<HistoryValue>(&item.value) {
                tx.execute(
                    "INSERT OR REPLACE INTO history (playlist_id, key, played_at, \
                     last_known_name) VALUES (?1, ?2, ?3, ?4)",
                    params![id, key, value.played_at, value.name],
                )?;
            }
            out.changed.history.insert(pid);
        }
        Kind::HistoryClear => {
            // What is newer than the mark stays.
            let ms = i64::try_from(item.stamp.ms).unwrap_or(i64::MAX);
            for (table, kind) in [("history", "history"), ("video_progress", "progress")] {
                tx.execute(
                    &format!(
                        "DELETE FROM {table} WHERE playlist_id = ?1 AND key NOT IN \
                         (SELECT key FROM sync_items WHERE list_uid = ?2 AND kind = ?3 \
                          AND ms >= ?4)"
                    ),
                    params![id, item.list.0, kind, ms],
                )?;
            }
            tx.execute(
                "DELETE FROM sync_items WHERE list_uid = ?1 AND kind IN ('history', 'progress') \
                 AND ms < ?2",
                params![item.list.0, ms],
            )?;
            out.changed.history.insert(pid);
        }
        Kind::Progress => {
            if item.deleted {
                tx.execute(
                    "DELETE FROM video_progress WHERE playlist_id = ?1 AND key = ?2",
                    params![id, key],
                )?;
            } else if let Some(value) = parse::<ProgressValue>(&item.value) {
                tx.execute(
                    "INSERT OR REPLACE INTO video_progress (playlist_id, key, position_ms, \
                     duration_ms, state, seq) VALUES (?1, ?2, ?3, ?4, ?5, \
                     (SELECT COALESCE(MAX(seq), 0) + 1 FROM video_progress WHERE playlist_id = ?1))",
                    params![
                        id,
                        key,
                        value.position_ms,
                        value.duration_ms,
                        if value.watched { "watched" } else { "partial" }
                    ],
                )?;
            }
            out.changed.history.insert(pid);
        }
        Kind::Track => {
            if item.deleted {
                tx.execute(
                    "DELETE FROM track_choices WHERE playlist_id = ?1 AND key = ?2",
                    params![id, key],
                )?;
                out.changed.tracks.insert(pid);
            } else if let Some(value) = parse::<TrackValue>(&item.value) {
                let audio = value.audio.as_ref();
                let sub = value.subtitles.as_ref();
                let mode = match (value.subtitles_off, sub) {
                    (true, _) => Some("off"),
                    (false, Some(_)) => Some("track"),
                    (false, None) => None,
                };
                tx.execute(
                    "INSERT OR REPLACE INTO track_choices (playlist_id, key, audio_lang, \
                     audio_title, audio_ordinal, sub_mode, sub_lang, sub_title, sub_ordinal) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        id,
                        key,
                        audio.and_then(|a| a.language.as_deref()),
                        audio.and_then(|a| a.title.as_deref()),
                        audio.map(|a| a.ordinal),
                        mode,
                        sub.and_then(|s| s.language.as_deref()),
                        sub.and_then(|s| s.title.as_deref()),
                        sub.map(|s| s.ordinal),
                    ],
                )?;
                out.changed.tracks.insert(pid);
            }
        }
        Kind::Member => {}
        Kind::List | Kind::Unknown(_) => {}
    }
    Ok(())
}

/// What a secret held before being written.
type Kept = Vec<(SecretId, Option<SecretUrl>)>;

/// Writes the addresses with credentials, all of them or none.
fn put_secrets(
    store: &dyn SecretStore,
    secrets: &[(SecretId, SecretUrl)],
) -> rusqlite::Result<Kept> {
    let mut kept = Kept::new();
    for (id, url) in secrets {
        let before = store.get(*id).unwrap_or(None);
        if let Err(err) = store.put(*id, url) {
            restore_secrets(store, kept);
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(err)));
        }
        kept.push((*id, before));
    }
    Ok(kept)
}

fn restore_secrets(store: &dyn SecretStore, kept: Kept) {
    for (id, before) in kept {
        let restored = match before {
            Some(url) => store.put(id, &url),
            None => store.delete(id),
        };
        if let Err(err) = restored {
            log::warn!("could not restore a secret: {err}");
        }
    }
}

/// Stores the changed items, their marks included.
fn write_items(
    tx: &Transaction<'_>,
    dir: &std::path::Path,
    mut items: Vec<Item>,
) -> rusqlite::Result<Outside> {
    let mut out = Outside::default();
    // Lists first, favorites before their order, "clear history" after what it wipes.
    items.sort_by_key(|i| (i.kind != Kind::List, i.kind.clone()));
    for item in &items {
        write_table(tx, dir, item, &mut out)?;
        if item.kind == Kind::Member {
            out.changed.members = true;
        }
        if item.kind == Kind::List && item.deleted {
            tx.execute("DELETE FROM sync_items WHERE list_uid = ?1", [item.list.0])?;
        }
        let value = matches!(item.kind, Kind::Member | Kind::Unknown(_)) && !item.deleted;
        let value = value.then(|| item.value.to_string());
        marks::write(
            tx,
            item.list,
            &item.kind,
            &item.key,
            item.stamp,
            item.deleted,
            value.as_deref(),
        )?;
    }
    // Lists renamed away from a taken name get back the key of their name.
    let names: Vec<(i64, String)> = tx
        .prepare("SELECT id, name FROM playlists")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, name) in names {
        tx.execute(
            "UPDATE OR IGNORE playlists SET name_key = ?2 WHERE id = ?1",
            params![id, name.to_lowercase()],
        )?;
    }
    for &pid in &out.changed.history {
        // The same limits as for what is played here, with the oldest forgotten.
        let progress = i64::try_from(PROGRESS_LIMIT).unwrap_or(i64::MAX);
        for (kind, limit, sql) in [
            (
                Kind::History,
                HISTORY_LIMIT,
                "DELETE FROM history WHERE playlist_id = ?1 AND key NOT IN \
                 (SELECT key FROM history WHERE playlist_id = ?1 \
                  ORDER BY played_at DESC, rowid DESC LIMIT ?2) RETURNING key",
            ),
            (
                Kind::Progress,
                progress,
                "DELETE FROM video_progress WHERE playlist_id = ?1 AND key NOT IN \
                 (SELECT v.key FROM video_progress v \
                  JOIN playlists p ON p.id = v.playlist_id \
                  LEFT JOIN sync_items s \
                  ON s.list_uid = p.uid AND s.kind = 'progress' AND s.key = v.key \
                  WHERE v.playlist_id = ?1 \
                  ORDER BY s.ms DESC, s.n DESC, v.seq DESC LIMIT ?2) RETURNING key",
            ),
        ] {
            let dropped: Vec<String> = tx
                .prepare(sql)?
                .query_map(params![pid.0, limit], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for key in dropped {
                marks::forget(tx, pid.0, &kind, &key)?;
            }
        }
    }
    Ok(out)
}

impl SqliteChanges {
    /// A copy of the database as it is now, next to it.
    pub fn copy_database(&self, name: &str) -> Result<(), StoreError> {
        let target = self.store.dir().join(name);
        match std::fs::remove_file(&target) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(StoreError::Io(err.to_string())),
        }
        let target = target.to_string_lossy().into_owned();
        self.store
            .call(move |c| c.execute("VACUUM INTO ?1", [target]).map(|_| ()))
    }

    pub fn playlist_of(&self, list: ListUid) -> Result<Option<PlaylistId>, StoreError> {
        self.store
            .call(move |c| Ok(playlist_of(c, list)?.map(PlaylistId)))
    }

    pub fn uid_of(&self, id: PlaylistId) -> Result<Option<ListUid>, StoreError> {
        self.store.call(move |c| marks::uid(c, id.0))
    }

    /// The lists received from another device, with the name of that device.
    pub fn copies(&self) -> Result<HashMap<PlaylistId, String>, StoreError> {
        type Row = (i64, [u8; 16]);
        let (own, rows): (DeviceId, Vec<Row>) = self.store.call(|c| {
            let rows = c
                .prepare("SELECT id, origin_device FROM playlists WHERE origin_device IS NOT NULL")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            Ok((marks::device(c)?, rows))
        })?;
        if rows.is_empty() {
            return Ok(HashMap::new());
        }
        // Names are in the member items, deleted or not.
        let names: Vec<(String, String)> = self.store.call(|c| {
            c.prepare(
                "SELECT key, value FROM sync_items WHERE kind = 'member' AND value IS NOT NULL",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
        })?;
        Ok(rows
            .into_iter()
            .filter(|(_, origin)| *origin != own.0)
            .map(|(id, origin)| {
                let prefix = to_hex(&origin);
                let name = names
                    .iter()
                    .find(|(key, _)| key.starts_with(&prefix))
                    .and_then(|(_, value)| {
                        let value: Value = serde_json::from_str(value).ok()?;
                        Some(value.get("name")?.as_str()?.to_owned())
                    })
                    // The device left: its identifier is all there is.
                    .unwrap_or_else(|| prefix[..8].to_owned());
                (PlaylistId(id), name)
            })
            .collect())
    }

    pub fn new(store: SqliteStore, secrets: Arc<dyn SecretStore>) -> Self {
        Self { store, secrets }
    }

    /// Puts back the addresses kept in the secret store.
    fn fill(&self, reads: Vec<Read>) -> Result<Vec<Item>, StoreError> {
        let secret = |id| {
            self.secrets
                .get(id)
                .map_err(|e| StoreError::Io(e.to_string()))
        };
        let mut items = Vec::with_capacity(reads.len());
        for mut read in reads {
            if let Some(id) = read.playlist {
                if read.secret_source {
                    match secret(SecretId::Playlist(id))? {
                        Some(url) => {
                            read.item.value["source"]["url"] = url.expose().into();
                        }
                        // Without its address the list cannot be shared.
                        None => continue,
                    }
                }
                if read.secret_guide {
                    let url = secret(SecretId::Guide(id))?;
                    // Empty, not absent: absent would delete the address of the others.
                    read.item.value["guide_url"] =
                        url.map_or_else(|| "".into(), |u| u.expose().into());
                }
            }
            items.push(read.item);
        }
        Ok(items)
    }

    fn read(&self, after: u64, limit: usize) -> Result<(Vec<Item>, u64), StoreError> {
        let (reads, until) = self.store.call(move |c| read_items(c, after, limit))?;
        Ok((self.fill(reads)?, until))
    }

    /// Gives lists their new uid, writes `items` and removes `gone` in one transaction; then
    /// what is outside it.
    fn commit(
        &self,
        renames: HashMap<ListUid, ListUid>,
        items: Vec<Item>,
        gone: Vec<Item>,
    ) -> Result<Changed, StoreError> {
        let dir = self.store.dir().to_owned();
        let secrets = Arc::clone(&self.secrets);
        let out = self.store.call(move |c| {
            // Secrets are written outside the database: if the process dies before the end,
            // this mark says that some may be left without a list (R-70).
            c.execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, '1')",
                [PENDING],
            )?;
            let tx = c.transaction()?;
            // Removing is writing a deletion that leaves no mark.
            let mut out = Outside::default();
            for (old, new) in &renames {
                tx.execute(
                    "UPDATE playlists SET uid = ?2 WHERE uid = ?1",
                    params![old.0, new.0],
                )?;
                tx.execute(
                    "UPDATE OR REPLACE sync_items SET list_uid = ?2 WHERE list_uid = ?1",
                    params![old.0, new.0],
                )?;
            }
            for item in &gone {
                let deletion = Item {
                    deleted: true,
                    ..item.clone()
                };
                write_table(&tx, &dir, &deletion, &mut out)?;
                tx.execute(
                    "DELETE FROM sync_items WHERE list_uid = ?1 AND kind = ?2 AND key = ?3",
                    params![item.list.0, item.kind.name(), item.key],
                )?;
            }
            let written = write_items(&tx, &dir, items)?;
            let kept = put_secrets(&*secrets, &written.secrets)?;
            tx.execute("DELETE FROM settings WHERE key = ?1", [PENDING])?;
            if let Err(err) = tx.commit() {
                restore_secrets(&*secrets, kept);
                return Err(err);
            }
            let mut changed = written.changed;
            changed.removed.extend(out.changed.removed.iter().copied());
            changed
                .favorites
                .extend(out.changed.favorites.iter().copied());
            changed
                .hidden_groups
                .extend(out.changed.hidden_groups.iter().copied());
            changed.history.extend(out.changed.history.iter().copied());
            out.changed = changed;
            out.forget.extend(written.forget);
            out.removed_files.extend(written.removed_files);
            Ok(out)
        })?;
        for id in out.forget {
            if let Err(err) = self.secrets.delete(id) {
                log::warn!("could not forget a secret: {err}");
            }
        }
        for id in out.removed_files {
            self.store.remove_playlist_files(id);
        }
        Ok(out.changed)
    }
}

/// The lists of `current` that `next` has under another uid, by joining a group or importing.
fn renames(current: &State, next: &State, device: DeviceId) -> HashMap<ListUid, ListUid> {
    let live = |state: &State, uid| {
        state
            .get(uid, &Kind::List, "")
            .is_some_and(|i: &Item| !i.deleted)
    };
    let mut new: Vec<&Item> = next
        .items()
        .filter(|i| i.kind == Kind::List && !i.deleted)
        .filter(|i| current.get(i.list, &Kind::List, "").is_none())
        .collect();
    let mut out = HashMap::new();
    for item in current.items() {
        if item.kind != Kind::List || item.deleted || live(next, item.list) {
            continue;
        }
        let fresh = fresh_uid(item.list, device);
        let origin = source(item);
        let found = new.iter().position(|n| n.list == fresh).or_else(|| {
            new.iter()
                .position(|n| origin.is_some() && source(n) == origin)
        });
        if let Some(found) = found {
            out.insert(item.list, new.remove(found).list);
        }
    }
    out
}

fn renamed(state: State, renames: &HashMap<ListUid, ListUid>) -> State {
    let mut out = State::default();
    let items = state.into_items().into_iter().map(|mut item| {
        if let Some(&uid) = renames.get(&item.list) {
            item.list = uid;
        }
        item
    });
    merge(&mut out, items, &Horizons::new());
    out
}

/// The setting that says a write of shared data did not finish.
const PENDING: &str = "import_pending";

/// How far past the last list to look: the numbers of lists that were never kept.
const ORPHAN_RANGE: i64 = 100;

impl SqliteChanges {
    /// Removes the addresses with credentials left without a list by a write that was cut
    /// short (R-70). Does nothing otherwise.
    pub fn clean_orphan_secrets(&self) -> Result<(), StoreError> {
        let orphans = self.store.call(|c| {
            let pending: Option<String> = c
                .query_row(
                    "SELECT value FROM settings WHERE key = ?1",
                    [PENDING],
                    |r| r.get(0),
                )
                .optional()?;
            if pending.is_none() {
                return Ok(None);
            }
            let kept: Vec<i64> = c
                .prepare("SELECT id FROM playlists")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let last = kept.iter().copied().max().unwrap_or(0);
            Ok(Some(
                (1..=last + ORPHAN_RANGE)
                    .filter(|id| !kept.contains(id))
                    .collect::<Vec<_>>(),
            ))
        })?;
        let Some(orphans) = orphans else {
            return Ok(());
        };
        for id in orphans {
            for secret in SecretId::of_playlist(PlaylistId(id)) {
                if let Err(err) = self.secrets.delete(secret) {
                    // The mark stays: tried again the next time.
                    log::warn!("could not forget a secret: {err}");
                    return Ok(());
                }
            }
        }
        self.store.call(|c| {
            c.execute("DELETE FROM settings WHERE key = ?1", [PENDING])
                .map(|_| ())
        })
    }
}

/// The largest file of a list that is sent to other devices (R-68).
pub const MAX_SHARED_FILE: u64 = 64 * 1024 * 1024;

fn hash_file(path: &std::path::Path) -> Option<[u8; 32]> {
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(std::fs::File::open(path).ok()?).ok()?;
    Some(*hasher.finalize().as_bytes())
}

impl ChangeLog for SqliteChanges {
    fn device(&self) -> Result<DeviceId, StoreError> {
        self.store.call(|c| marks::device(c))
    }

    fn state(&self) -> Result<State, StoreError> {
        let (items, _) = self.read(0, usize::MAX)?;
        let mut state = State::default();
        merge(&mut state, items, &Horizons::new());
        Ok(state)
    }

    fn members(&self) -> Result<Vec<Item>, StoreError> {
        self.store.call(|c| {
            c.prepare(
                "SELECT key, ms, n, device, deleted, value FROM sync_items WHERE kind = 'member'",
            )?
            .query_map([], |r| {
                Ok(Item {
                    list: ListUid::NONE,
                    kind: Kind::Member,
                    key: r.get(0)?,
                    stamp: stamp_of(r.get(1)?, r.get(2)?, r.get(3)?),
                    deleted: r.get(4)?,
                    value: r
                        .get::<_, Option<String>>(5)?
                        .and_then(|text| serde_json::from_str(&text).ok())
                        .unwrap_or(Value::Null),
                })
            })?
            .collect()
        })
    }

    fn changes_since(&self, after: u64, limit: usize) -> Result<(Vec<Item>, u64), StoreError> {
        self.read(after, limit)
    }

    fn last_seq(&self) -> Result<u64, StoreError> {
        self.store.call(|c| {
            c.query_row("SELECT COALESCE(MAX(seq), 0) FROM sync_items", [], |r| {
                r.get::<_, i64>(0)
            })
            .map(|seq| u64::try_from(seq).unwrap_or(0))
        })
    }

    fn apply(&self, items: Vec<Item>) -> Result<Changed, StoreError> {
        let mut state = self.state()?;
        let horizons = self.store.call(|c| horizons(c))?;
        let device = self.device()?;
        let mut changed = merge(&mut state, items, &horizons);
        if changed.is_empty() {
            return Ok(Changed::default());
        }
        let mut clock = HybridClock::new(device);
        for item in state.items() {
            clock.observe(item.stamp);
        }
        for renamed in name_duplicates(&mut state, &mut clock, marks::now_ms()) {
            changed.retain(|i| !(i.list == renamed.list && i.kind == Kind::List));
            changed.push(renamed);
        }
        self.commit(HashMap::new(), changed, Vec::new())
    }

    fn replace(&self, state: State) -> Result<Changed, StoreError> {
        let current = self.state()?;
        // A list that goes on under another uid is the same one: it keeps its identifier,
        // its file and what is saved of it.
        let renames = renames(&current, &state, self.device()?);
        let current = renamed(current, &renames);
        let mut items = Vec::new();
        for item in state.items() {
            if current.get(item.list, &item.kind, &item.key) != Some(item) {
                items.push(item.clone());
            }
        }
        // What the new state does not mention at all goes, leaving no mark.
        let gone: BTreeMap<_, _> = current
            .items()
            .filter(|i| state.get(i.list, &i.kind, &i.key).is_none())
            .map(|i| ((i.list, i.kind.clone(), i.key.clone()), i.clone()))
            .collect();
        self.commit(renames, items, gone.into_values().collect())
    }

    fn missing_files(&self) -> Result<Vec<SharedFile>, StoreError> {
        type Row = ([u8; 16], String, Vec<u8>, Option<Vec<u8>>);
        let rows: Vec<Row> = self.store.call(|c| {
            c.prepare(
                "SELECT uid, file_path, origin_hash, content_hash FROM playlists \
                 WHERE origin_hash IS NOT NULL AND file_path IS NOT NULL",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect()
        })?;
        Ok(rows
            .into_iter()
            .filter(|(_, path, wanted, loaded)| {
                let there = std::path::Path::new(path).exists();
                !(there && loaded.as_ref() == Some(wanted))
                    && hash_file(path.as_ref()).is_none_or(|h| h.as_slice() != wanted)
            })
            .map(|(uid, _, wanted, _)| SharedFile {
                list: ListUid(uid),
                hash: to_hex(&wanted),
            })
            .collect())
    }

    fn file_path(&self, hash: &str) -> Result<Option<PathBuf>, StoreError> {
        let Some(wanted) = from_hex::<32>(hash) else {
            return Ok(None);
        };
        let paths: Vec<String> = self.store.call(move |c| {
            c.prepare(
                "SELECT file_path FROM playlists WHERE file_path IS NOT NULL \
                 AND (content_hash = ?1 OR origin_hash = ?1)",
            )?
            .query_map([wanted.to_vec()], |r| r.get(0))?
            .collect()
        })?;
        // The file may have changed since: only what still matches is sent.
        Ok(paths.into_iter().map(PathBuf::from).find(|path| {
            std::fs::metadata(path).is_ok_and(|m| m.len() <= MAX_SHARED_FILE)
                && hash_file(path) == Some(wanted)
        }))
    }

    fn store_file(&self, list: ListUid, content: &[u8]) -> Result<Changed, StoreError> {
        let found: Option<(i64, String, Vec<u8>)> = self.store.call(move |c| {
            c.query_row(
                "SELECT id, file_path, origin_hash FROM playlists \
                 WHERE uid = ?1 AND origin_hash IS NOT NULL",
                [list.0],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
        })?;
        let mut changed = Changed::default();
        let Some((id, path, wanted)) = found else {
            return Ok(changed);
        };
        // What was asked for may have been replaced meanwhile.
        if blake3::hash(content).as_bytes().as_slice() != wanted {
            return Ok(changed);
        }
        let path = PathBuf::from(path);
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let part = path.with_extension("part");
            std::fs::write(&part, content)?;
            std::fs::rename(&part, &path)
        };
        write().map_err(|e| StoreError::Io(e.to_string()))?;
        changed.lists.insert(PlaylistId(id));
        Ok(changed)
    }

    fn peers(&self) -> Result<Vec<Peer>, StoreError> {
        self.store.call(|c| {
            c.prepare(
                "SELECT device, sent_seq, last_contact, last_address FROM sync_peers \
                 ORDER BY device",
            )?
            .query_map([], |r| {
                Ok(Peer {
                    device: DeviceId(r.get(0)?),
                    sent_seq: u64::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                    last_contact: r.get::<_, Option<i64>>(2)?.map(Timestamp),
                    last_address: r.get(3)?,
                })
            })?
            .collect()
        })
    }

    fn save_peer(&self, peer: &Peer) -> Result<(), StoreError> {
        let peer = peer.clone();
        self.store.call(move |c| {
            c.execute(
                "INSERT OR REPLACE INTO sync_peers (device, sent_seq, last_contact, last_address) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    peer.device.0,
                    i64::try_from(peer.sent_seq).unwrap_or(i64::MAX),
                    peer.last_contact.map(|t| t.0),
                    peer.last_address
                ],
            )
            .map(drop)
        })
    }

    fn remove_peer(&self, device: DeviceId) -> Result<(), StoreError> {
        self.store.call(move |c| {
            c.execute("DELETE FROM sync_peers WHERE device = ?1", [device.0])
                .map(drop)
        })
    }
}
