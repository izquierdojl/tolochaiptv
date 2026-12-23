//! [`Store`] over SQLite (contracts/core-services.md; data-model.md).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::{OptionalExtension, Row, params};
use tolocha_core::guide::{GuideError, GuideOutcome, GuideSummary};
use tolocha_core::identity::ChannelKey;
use tolocha_core::model::{
    CertificateProblem, Favorite, GuideMode, HistoryEntry, Language, LoadError, LoadOutcome,
    PlaylistId, PlaylistName, RefreshPolicy, Settings, StartupChannel, Timestamp,
};
use tolocha_core::ports::{
    Clock, GuideInfo, GuideStore, PlaylistDraft, Store, StoreError, StoredPlaylist, StoredSource,
    StoredUrl,
};
use tolocha_core::progress::{PROGRESS_LIMIT, Progress, ProgressState};
use tolocha_core::redact::{RedactedUrl, SecretUrl};
use tolocha_core::snapshot::PlaylistSnapshot;
use tolocha_core::sync::item::Kind;
use tolocha_core::tracks::{SubtitleChoice, TrackChoice, TrackRef};

use crate::db::{Db, DbError};
use crate::logos::FsLogoCache;
use crate::marks;

/// History entries kept per playlist (data-model.md HistoryEntry; FR-030).
pub const HISTORY_LIMIT: i64 = tolocha_core::history::HISTORY_LIMIT as i64;

const DB_FILE: &str = "tolocha.sqlite";

/// SQLite-backed store. All data lives under one directory.
#[derive(Debug, Clone)]
pub struct SqliteStore {
    db: Db,
    dir: PathBuf,
    locale: Option<String>,
}

impl SqliteStore {
    /// Opens the store in `dir`. `locale` is the system locale, used for default settings.
    pub fn open(dir: &Path, locale: Option<&str>) -> Result<Self, StoreError> {
        std::fs::create_dir_all(dir).map_err(|e| StoreError::Io(e.kind().to_string()))?;
        let db = Db::open(&dir.join(DB_FILE)).map_err(db_err)?;
        Ok(Self {
            db,
            dir: dir.to_owned(),
            locale: locale.map(str::to_owned),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The logo cache kept next to the database, holding up to `limit` bytes.
    pub fn logo_cache(&self, clock: Arc<dyn Clock>, limit: u64) -> Result<FsLogoCache, StoreError> {
        FsLogoCache::new(self.db.clone(), &self.dir, clock, limit)
    }

    /// What a removed playlist leaves outside the database.
    pub(crate) fn remove_playlist_files(&self, id: PlaylistId) {
        let _ = std::fs::remove_file(snapshot_path(&self.dir, id));
        let _ = crate::guide::SqliteGuides::new(&self.dir).remove(id);
    }

    pub(crate) fn call<T, F>(&self, f: F) -> Result<T, StoreError>
    where
        T: Send + 'static,
        F: FnOnce(&mut rusqlite::Connection) -> rusqlite::Result<T> + Send + 'static,
    {
        self.db.call(f).map_err(db_err)
    }
}

fn db_err(err: DbError) -> StoreError {
    match err {
        DbError::Sqlite(msg) if msg.contains("playlists.name_key") => StoreError::DuplicateName,
        DbError::Sqlite(msg) => StoreError::Io(msg),
        DbError::Closed => StoreError::Io("database closed".into()),
    }
}

// --- encoding helpers ------------------------------------------------------------------------

/// A change to a row that is not there.
fn found(changed: usize) -> Result<(), StoreError> {
    if changed == 0 {
        Err(StoreError::NotFound)
    } else {
        Ok(())
    }
}

fn refresh_to_str(r: RefreshPolicy) -> &'static str {
    match r {
        RefreshPolicy::OnStartup => "startup",
        RefreshPolicy::Daily => "daily",
        RefreshPolicy::Never => "never",
    }
}

fn refresh_from_str(s: &str) -> RefreshPolicy {
    match s {
        "startup" => RefreshPolicy::OnStartup,
        "daily" => RefreshPolicy::Daily,
        _ => RefreshPolicy::Never,
    }
}

/// Compact text form of a [`LoadOutcome`]: `ok|channels|skipped|duplicates` or
/// `failed|reason|at`.
fn outcome_to_str(o: &LoadOutcome) -> String {
    match o {
        LoadOutcome::Ok {
            channels,
            skipped,
            duplicates,
        } => {
            format!("ok|{channels}|{skipped}|{duplicates}")
        }
        LoadOutcome::Failed { reason, at } => {
            let reason = match reason {
                LoadError::Unreachable => "unreachable".to_owned(),
                LoadError::Timeout => "timeout".to_owned(),
                LoadError::HttpStatus(code) => format!("http:{code}"),
                LoadError::Certificate(problem) => format!("cert:{}", certificate_name(*problem)),
                LoadError::NotM3u {
                    looks_like_stream: true,
                } => "notm3u:stream".to_owned(),
                LoadError::NotM3u {
                    looks_like_stream: false,
                } => "notm3u".to_owned(),
                LoadError::Empty => "empty".to_owned(),
                LoadError::Io => "io".to_owned(),
                LoadError::Cancelled => "cancelled".to_owned(),
            };
            format!("failed|{reason}|{}", at.0)
        }
    }
}

fn certificate_name(problem: CertificateProblem) -> &'static str {
    match problem {
        CertificateProblem::Expired => "expired",
        CertificateProblem::UnknownIssuer => "issuer",
        CertificateProblem::NameMismatch => "name",
        CertificateProblem::Other => "other",
    }
}

fn certificate_from_name(name: &str) -> Option<CertificateProblem> {
    Some(match name {
        "expired" => CertificateProblem::Expired,
        "issuer" => CertificateProblem::UnknownIssuer,
        "name" => CertificateProblem::NameMismatch,
        "other" => CertificateProblem::Other,
        _ => return None,
    })
}

fn outcome_from_str(s: &str) -> Option<LoadOutcome> {
    let mut parts = s.split('|');
    match parts.next()? {
        "ok" => Some(LoadOutcome::Ok {
            channels: parts.next()?.parse().ok()?,
            skipped: parts.next()?.parse().ok()?,
            duplicates: parts.next()?.parse().ok()?,
        }),
        "failed" => {
            let reason = match parts.next()? {
                "unreachable" => LoadError::Unreachable,
                "timeout" => LoadError::Timeout,
                "notm3u:stream" => LoadError::NotM3u {
                    looks_like_stream: true,
                },
                "notm3u" => LoadError::NotM3u {
                    looks_like_stream: false,
                },
                "empty" => LoadError::Empty,
                "io" => LoadError::Io,
                "cancelled" => LoadError::Cancelled,
                other if other.starts_with("cert:") => {
                    LoadError::Certificate(certificate_from_name(other.strip_prefix("cert:")?)?)
                }
                other => LoadError::HttpStatus(other.strip_prefix("http:")?.parse().ok()?),
            };
            Some(LoadOutcome::Failed {
                reason,
                at: Timestamp(parts.next()?.parse().ok()?),
            })
        }
        _ => None,
    }
}

/// Columns persisted for a source: (kind, url, redacted, has_secret, file_path, original_name).
type SourceColumns = (
    &'static str,
    Option<String>,
    Option<String>,
    bool,
    Option<String>,
    Option<String>,
);

fn source_columns(source: &StoredSource) -> SourceColumns {
    match source {
        StoredSource::Url {
            url,
            redacted,
            has_secret,
        } => (
            "url",
            // Never persist a URL that carries credentials, whatever the caller passed.
            url.as_ref()
                .filter(|u| !*has_secret && !u.has_credentials())
                .map(|u| u.expose().to_owned()),
            Some(redacted.as_str().to_owned()),
            *has_secret,
            None,
            None,
        ),
        StoredSource::File { path } => (
            "file",
            None,
            None,
            false,
            Some(path.to_string_lossy().into_owned()),
            None,
        ),
        StoredSource::ImportedFile {
            original_name,
            stored,
        } => (
            "imported",
            None,
            None,
            false,
            Some(stored.to_string_lossy().into_owned()),
            Some(original_name.clone()),
        ),
    }
}

const PLAYLIST_COLUMNS: &str = "id, name, source_kind, source_url, source_redacted, has_secret, \
     file_path, original_name, user_agent, referrer, refresh_policy, last_success_at, \
     last_outcome, last_used_at, content_hash, guide_mode, guide_url, guide_redacted, \
     guide_has_secret, guide_declared_url, guide_declared_redacted, guide_declared_has_secret, \
     guide_success_at, guide_outcome, guide_attempted_at, guide_attempts";

fn mode_to_str(mode: GuideMode) -> &'static str {
    match mode {
        GuideMode::Ask => "ask",
        GuideMode::Auto => "auto",
        GuideMode::Custom => "custom",
        GuideMode::Off => "off",
    }
}

fn mode_from_str(s: &str) -> GuideMode {
    match s {
        "auto" => GuideMode::Auto,
        "custom" => GuideMode::Custom,
        "off" => GuideMode::Off,
        _ => GuideMode::Ask,
    }
}

/// `ok|channels|programmes|discarded|truncated` or `failed|reason`.
fn guide_outcome_to_str(outcome: GuideOutcome) -> String {
    match outcome {
        GuideOutcome::Ok(s) => format!(
            "ok|{}|{}|{}|{}",
            s.channels,
            s.programmes,
            s.discarded,
            u8::from(s.truncated)
        ),
        GuideOutcome::Failed(error) => {
            let reason = match error {
                GuideError::Unreachable => "unreachable".to_owned(),
                GuideError::Timeout => "timeout".to_owned(),
                GuideError::HttpStatus(code) => format!("http:{code}"),
                GuideError::Certificate(problem) => format!("cert:{}", certificate_name(problem)),
                GuideError::NotAGuide => "notaguide".to_owned(),
                GuideError::UnsupportedFormat => "format".to_owned(),
                GuideError::TooLarge => "toolarge".to_owned(),
                GuideError::NoMatch => "nomatch".to_owned(),
                GuideError::NoSpace => "nospace".to_owned(),
                GuideError::Io => "io".to_owned(),
                GuideError::Cancelled => "cancelled".to_owned(),
            };
            format!("failed|{reason}")
        }
    }
}

fn guide_outcome_from_str(s: &str) -> Option<GuideOutcome> {
    let mut parts = s.split('|');
    match parts.next()? {
        "ok" => Some(GuideOutcome::Ok(GuideSummary {
            channels: parts.next()?.parse().ok()?,
            programmes: parts.next()?.parse().ok()?,
            discarded: parts.next()?.parse().ok()?,
            truncated: parts.next()? == "1",
        })),
        "failed" => Some(GuideOutcome::Failed(match parts.next()? {
            "unreachable" => GuideError::Unreachable,
            "timeout" => GuideError::Timeout,
            "notaguide" => GuideError::NotAGuide,
            "format" => GuideError::UnsupportedFormat,
            "toolarge" => GuideError::TooLarge,
            "nomatch" => GuideError::NoMatch,
            "nospace" => GuideError::NoSpace,
            "io" => GuideError::Io,
            "cancelled" => GuideError::Cancelled,
            other if other.starts_with("cert:") => {
                GuideError::Certificate(certificate_from_name(other.strip_prefix("cert:")?)?)
            }
            other => GuideError::HttpStatus(other.strip_prefix("http:")?.parse().ok()?),
        })),
        _ => None,
    }
}

/// (url, redacted, has_secret) of a guide address; never a URL with credentials.
fn url_columns(stored: Option<&StoredUrl>) -> (Option<String>, Option<String>, bool) {
    match stored {
        None => (None, None, false),
        Some(stored) => (
            stored
                .url
                .as_ref()
                .filter(|u| !stored.has_secret && !u.has_credentials())
                .map(|u| u.expose().to_owned()),
            Some(stored.redacted.as_str().to_owned()),
            stored.has_secret,
        ),
    }
}

/// The address stored from `column` on.
fn stored_url_from_row(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<StoredUrl>> {
    let url: Option<SecretUrl> = row.get::<_, Option<String>>(column)?.map(SecretUrl::new);
    let Some(text) = row.get::<_, Option<String>>(column + 1)? else {
        return Ok(None);
    };
    Ok(Some(StoredUrl {
        redacted: match &url {
            Some(url) => url.redacted(),
            None => RedactedUrl::from_raw(&text),
        },
        url,
        has_secret: row.get(column + 2)?,
    }))
}

fn playlist_from_row(row: &Row<'_>) -> rusqlite::Result<Option<StoredPlaylist>> {
    let kind: String = row.get(2)?;
    let file_path: Option<String> = row.get(6)?;
    let source = match kind.as_str() {
        "url" => {
            let url: Option<SecretUrl> = row.get::<_, Option<String>>(3)?.map(SecretUrl::new);
            let stored_redacted: Option<String> = row.get(4)?;
            // The stored text is already redacted; redacting it again is a no-op.
            let redacted = match (&url, stored_redacted) {
                (Some(url), _) => url.redacted(),
                (None, Some(text)) => RedactedUrl::from_raw(&text),
                (None, None) => RedactedUrl::from_raw(""),
            };
            StoredSource::Url {
                url,
                redacted,
                has_secret: row.get(5)?,
            }
        }
        "file" => StoredSource::File {
            path: PathBuf::from(file_path.unwrap_or_default()),
        },
        _ => StoredSource::ImportedFile {
            original_name: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
            stored: PathBuf::from(file_path.unwrap_or_default()),
        },
    };
    let Ok(name) = PlaylistName::new(row.get::<_, String>(1)?) else {
        return Ok(None);
    };
    let hash: Option<Vec<u8>> = row.get(14)?;
    Ok(Some(StoredPlaylist {
        id: PlaylistId(row.get(0)?),
        name,
        source,
        user_agent: row.get(8)?,
        referrer: row.get(9)?,
        refresh: refresh_from_str(&row.get::<_, String>(10)?),
        last_success_at: row.get::<_, Option<i64>>(11)?.map(Timestamp),
        last_attempt: row
            .get::<_, Option<String>>(12)?
            .as_deref()
            .and_then(outcome_from_str),
        last_used_at: Timestamp(row.get(13)?),
        content_hash: hash.and_then(|h| <[u8; 32]>::try_from(h).ok()),
        guide: GuideInfo {
            mode: mode_from_str(&row.get::<_, String>(15)?),
            custom: stored_url_from_row(row, 16)?,
            declared: stored_url_from_row(row, 19)?,
            success_at: row.get::<_, Option<i64>>(22)?.map(Timestamp),
            outcome: row
                .get::<_, Option<String>>(23)?
                .as_deref()
                .and_then(guide_outcome_from_str),
            attempted_at: row.get::<_, Option<i64>>(24)?.map(Timestamp),
            attempts: row.get(25)?,
        },
    }))
}

fn key_from_text(text: &str) -> Option<ChannelKey> {
    text.parse().ok()
}

impl Store for SqliteStore {
    fn playlists(&self) -> Result<Vec<StoredPlaylist>, StoreError> {
        self.call(|c| {
            let mut stmt = c.prepare(&format!(
                "SELECT {PLAYLIST_COLUMNS} FROM playlists ORDER BY id"
            ))?;
            let rows = stmt.query_map([], playlist_from_row)?;
            let mut out = Vec::new();
            for row in rows {
                out.extend(row?);
            }
            Ok(out)
        })
    }

    fn upsert_playlist(&self, draft: &PlaylistDraft) -> Result<PlaylistId, StoreError> {
        let draft = draft.clone();
        let result = self.call(move |c| {
            let tx = c.transaction()?;
            let (kind, url, redacted, has_secret, file_path, original_name) =
                source_columns(&draft.source);
            let name = draft.name.as_str().to_owned();
            let name_key = draft.name.uniqueness_key();
            let refresh = refresh_to_str(draft.refresh);
            let mode = mode_to_str(draft.guide_mode);
            let (guide_url, guide_redacted, guide_secret) =
                url_columns(draft.guide_custom.as_ref());
            let saved = match draft.id {
                None => {
                    tx.execute(
                        "INSERT INTO playlists (name, name_key, source_kind, source_url, \
                         source_redacted, has_secret, file_path, original_name, user_agent, \
                         referrer, refresh_policy, last_used_at, guide_mode, guide_url, \
                         guide_redacted, guide_has_secret, uid) \
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, \
                         ?15, ?16, randomblob(16))",
                        params![
                            name,
                            name_key,
                            kind,
                            url,
                            redacted,
                            has_secret,
                            file_path,
                            original_name,
                            draft.user_agent,
                            draft.referrer,
                            refresh,
                            draft.last_used_at.0,
                            mode,
                            guide_url,
                            guide_redacted,
                            guide_secret
                        ],
                    )?;
                    Some(tx.last_insert_rowid())
                }
                Some(id) => {
                    let changed = tx.execute(
                        "UPDATE playlists SET name = ?1, name_key = ?2, source_kind = ?3, \
                         source_url = ?4, source_redacted = ?5, has_secret = ?6, file_path = ?7, \
                         original_name = ?8, user_agent = ?9, referrer = ?10, \
                         refresh_policy = ?11, last_used_at = ?12, guide_mode = ?14, \
                         guide_url = ?15, guide_redacted = ?16, guide_has_secret = ?17, \
                         origin_device = CASE WHEN file_path IS ?7 THEN origin_device END, \
                         origin_hash = CASE WHEN file_path IS ?7 THEN origin_hash END \
                         WHERE id = ?13",
                        params![
                            name,
                            name_key,
                            kind,
                            url,
                            redacted,
                            has_secret,
                            file_path,
                            original_name,
                            draft.user_agent,
                            draft.referrer,
                            refresh,
                            draft.last_used_at.0,
                            id.0,
                            mode,
                            guide_url,
                            guide_redacted,
                            guide_secret
                        ],
                    )?;
                    (changed == 1).then_some(id.0)
                }
            };
            if let Some(id) = saved {
                marks::mark(&tx, id, &Kind::List, "", false)?;
            }
            tx.commit()?;
            Ok(saved)
        })?;
        result.map(PlaylistId).ok_or(StoreError::NotFound)
    }

    fn delete_playlist(&self, id: PlaylistId) -> Result<(), StoreError> {
        let deleted = self.call(move |c| {
            let tx = c.transaction()?;
            let uid = marks::uid(&tx, id.0)?;
            let deleted = tx.execute("DELETE FROM playlists WHERE id = ?1", [id.0])?;
            if let Some(uid) = uid {
                marks::mark_list_deleted(&tx, uid)?;
            }
            tx.commit()?;
            Ok(deleted)
        })?;
        if deleted == 0 {
            return Err(StoreError::NotFound);
        }
        self.remove_playlist_files(id);
        Ok(())
    }

    fn record_load(
        &self,
        id: PlaylistId,
        outcome: &LoadOutcome,
        success_at: Option<Timestamp>,
        content_hash: Option<[u8; 32]>,
    ) -> Result<(), StoreError> {
        let outcome = outcome_to_str(outcome);
        let changed = self.call(move |c| match success_at {
            Some(at) => {
                let tx = c.transaction()?;
                let hash = content_hash.map(|h| h.to_vec());
                let new_content: Option<bool> = tx
                    .query_row(
                        // Only the device that has the original says its content changed.
                        "SELECT source_kind <> 'url' AND content_hash IS NOT ?2 \
                         AND (origin_device IS NULL OR lower(hex(origin_device)) IS \
                         (SELECT value FROM settings WHERE key = 'device_id')) \
                         FROM playlists WHERE id = ?1",
                        params![id.0, hash],
                        |r| r.get(0),
                    )
                    .optional()?;
                let changed = tx.execute(
                    "UPDATE playlists SET last_outcome = ?1, last_success_at = ?2, \
                     content_hash = ?3 WHERE id = ?4",
                    params![outcome, at.0, hash, id.0],
                )?;
                if new_content == Some(true) {
                    marks::mark(&tx, id.0, &Kind::List, "", false)?;
                }
                tx.commit()?;
                Ok(changed)
            }
            None => c.execute(
                "UPDATE playlists SET last_outcome = ?1 WHERE id = ?2",
                params![outcome, id.0],
            ),
        })?;
        if changed == 0 {
            Err(StoreError::NotFound)
        } else {
            Ok(())
        }
    }

    fn touch_used(&self, id: PlaylistId, at: Timestamp) -> Result<(), StoreError> {
        let changed = self.call(move |c| {
            c.execute(
                "UPDATE playlists SET last_used_at = ?1 WHERE id = ?2",
                [at.0, id.0],
            )
        })?;
        if changed == 0 {
            Err(StoreError::NotFound)
        } else {
            Ok(())
        }
    }

    fn set_declared_guide(
        &self,
        id: PlaylistId,
        declared: Option<&StoredUrl>,
    ) -> Result<(), StoreError> {
        let (url, redacted, has_secret) = url_columns(declared);
        let changed = self.call(move |c| {
            c.execute(
                "UPDATE playlists SET guide_declared_url = ?1, guide_declared_redacted = ?2, \
                 guide_declared_has_secret = ?3 WHERE id = ?4",
                params![url, redacted, has_secret, id.0],
            )
        })?;
        found(changed)
    }

    fn set_guide_mode(&self, id: PlaylistId, mode: GuideMode) -> Result<(), StoreError> {
        let changed = self.call(move |c| {
            let tx = c.transaction()?;
            let changed = tx.execute(
                "UPDATE playlists SET guide_mode = ?1 WHERE id = ?2 AND guide_mode <> ?1",
                params![mode_to_str(mode), id.0],
            )?;
            if changed == 1 {
                marks::mark(&tx, id.0, &Kind::List, "", false)?;
            }
            tx.commit()?;
            tx_count(c, id.0)
        })?;
        found(changed)
    }

    fn record_guide(&self, id: PlaylistId, guide: &GuideInfo) -> Result<(), StoreError> {
        let success = guide.success_at.map(|t| t.0);
        let attempted = guide.attempted_at.map(|t| t.0);
        let outcome = guide.outcome.map(guide_outcome_to_str);
        let attempts = guide.attempts;
        let changed = self.call(move |c| {
            c.execute(
                "UPDATE playlists SET guide_success_at = ?1, guide_outcome = ?2, \
                 guide_attempted_at = ?3, guide_attempts = ?4 WHERE id = ?5",
                params![success, outcome, attempted, attempts, id.0],
            )
        })?;
        found(changed)
    }

    fn load_snapshot(&self, id: PlaylistId) -> Result<Option<PlaylistSnapshot>, StoreError> {
        crate::snapshot::read(&snapshot_path(&self.dir, id))
            .map_err(|e| StoreError::Io(e.kind().to_string()))
    }

    fn save_snapshot(&self, id: PlaylistId, snapshot: &PlaylistSnapshot) -> Result<(), StoreError> {
        let bytes = crate::snapshot::encode(snapshot)?;
        crate::snapshot::write_atomic(&snapshot_path(&self.dir, id), &bytes)
            .map_err(|e| StoreError::Io(e.kind().to_string()))
    }

    fn favorites(&self, id: PlaylistId) -> Result<Vec<Favorite>, StoreError> {
        self.call(move |c| {
            let mut stmt = c.prepare(
                "SELECT key, position, last_known_name FROM favorites WHERE playlist_id = ?1 \
                 ORDER BY position",
            )?;
            let rows = stmt.query_map([id.0], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, u32>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (key, position, last_known_name) = row?;
                if let Some(key) = key_from_text(&key) {
                    out.push(Favorite {
                        playlist_id: id,
                        key,
                        position,
                        last_known_name,
                    });
                }
            }
            Ok(out)
        })
    }

    fn set_favorites(&self, id: PlaylistId, favorites: &[Favorite]) -> Result<(), StoreError> {
        let favorites = favorites.to_vec();
        self.call(move |c| {
            let tx = c.transaction()?;
            let before: Vec<(String, String)> = tx
                .prepare(
                    "SELECT key, last_known_name FROM favorites WHERE playlist_id = ?1 \
                     ORDER BY position",
                )?
                .query_map([id.0], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            tx.execute("DELETE FROM favorites WHERE playlist_id = ?1", [id.0])?;
            for fav in &favorites {
                tx.execute(
                    "INSERT OR REPLACE INTO favorites (playlist_id, key, position, last_known_name) \
                     VALUES (?1, ?2, ?3, ?4)",
                    params![id.0, fav.key.to_string(), fav.position, fav.last_known_name],
                )?;
            }
            mark_favorites(&tx, id.0, &before, &favorites)?;
            tx.commit()
        })
    }

    fn track_choice(&self, id: PlaylistId, key: &ChannelKey) -> Result<TrackChoice, StoreError> {
        let key = key.to_string();
        self.call(move |c| {
            c.query_row(
                "SELECT audio_lang, audio_title, audio_ordinal, sub_mode, sub_lang, sub_title, \
                 sub_ordinal FROM track_choices WHERE playlist_id = ?1 AND key = ?2",
                params![id.0, key],
                |r| {
                    let audio = r.get::<_, Option<u32>>(2)?;
                    let audio = match audio {
                        Some(ordinal) => Some(TrackRef {
                            language: r.get(0)?,
                            title: r.get(1)?,
                            ordinal,
                        }),
                        None => None,
                    };
                    let subtitles = match r.get::<_, Option<String>>(3)?.as_deref() {
                        Some("off") => Some(SubtitleChoice::Off),
                        Some("track") => Some(SubtitleChoice::Track(TrackRef {
                            language: r.get(4)?,
                            title: r.get(5)?,
                            ordinal: r.get::<_, Option<u32>>(6)?.unwrap_or(1),
                        })),
                        _ => None,
                    };
                    Ok(TrackChoice { audio, subtitles })
                },
            )
            .optional()
        })
        .map(Option::unwrap_or_default)
    }

    fn set_track_choice(
        &self,
        id: PlaylistId,
        key: &ChannelKey,
        choice: &TrackChoice,
    ) -> Result<(), StoreError> {
        let (key, choice) = (key.to_string(), choice.clone());
        self.call(move |c| {
            let audio = choice.audio.as_ref();
            let (mode, sub) = match &choice.subtitles {
                None => (None, None),
                Some(SubtitleChoice::Off) => (Some("off"), None),
                Some(SubtitleChoice::Track(track)) => (Some("track"), Some(track)),
            };
            let tx = c.transaction()?;
            tx.execute(
                "INSERT OR REPLACE INTO track_choices (playlist_id, key, audio_lang, audio_title, \
                 audio_ordinal, sub_mode, sub_lang, sub_title, sub_ordinal) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    id.0,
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
            marks::mark(&tx, id.0, &Kind::Track, &key, false)?;
            tx.commit()
        })
    }

    fn record_play(
        &self,
        id: PlaylistId,
        key: &ChannelKey,
        name: &str,
        at: Timestamp,
    ) -> Result<(), StoreError> {
        let (key, name) = (key.to_string(), name.to_owned());
        self.call(move |c| {
            let tx = c.transaction()?;
            tx.execute(
                "INSERT INTO history (playlist_id, key, played_at, last_known_name) \
                 VALUES (?1, ?2, ?3, ?4) ON CONFLICT (playlist_id, key) DO UPDATE SET \
                 played_at = excluded.played_at, last_known_name = excluded.last_known_name",
                params![id.0, key, at.0, name],
            )?;
            marks::mark(&tx, id.0, &Kind::History, &key, false)?;
            let dropped: Vec<String> = tx
                .prepare(
                    "DELETE FROM history WHERE playlist_id = ?1 AND key NOT IN \
                     (SELECT key FROM history WHERE playlist_id = ?1 \
                      ORDER BY played_at DESC, rowid DESC LIMIT ?2) RETURNING key",
                )?
                .query_map(params![id.0, HISTORY_LIMIT], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for key in dropped {
                marks::forget(&tx, id.0, &Kind::History, &key)?;
            }
            tx.commit()
        })
    }

    fn history(&self, id: PlaylistId) -> Result<Vec<HistoryEntry>, StoreError> {
        self.call(move |c| {
            let mut stmt = c.prepare(
                "SELECT key, played_at, last_known_name FROM history WHERE playlist_id = ?1 \
                 ORDER BY played_at DESC, rowid DESC",
            )?;
            let rows = stmt.query_map([id.0], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (key, at, last_known_name) = row?;
                if let Some(key) = key_from_text(&key) {
                    out.push(HistoryEntry {
                        playlist_id: id,
                        key,
                        played_at: Timestamp(at),
                        last_known_name,
                    });
                }
            }
            Ok(out)
        })
    }

    fn clear_history(&self, id: PlaylistId) -> Result<(), StoreError> {
        self.call(move |c| {
            let tx = c.transaction()?;
            tx.execute("DELETE FROM history WHERE playlist_id = ?1", [id.0])?;
            marks::mark_history_cleared(&tx, id.0)?;
            tx.commit()
        })
    }

    fn progress(&self, id: PlaylistId) -> Result<Vec<Progress>, StoreError> {
        self.call(move |c| {
            let mut stmt = c.prepare(
                "SELECT key, position_ms, duration_ms, state FROM video_progress \
                 WHERE playlist_id = ?1 ORDER BY seq",
            )?;
            let rows = stmt.query_map([id.0], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (key, position_ms, duration_ms, state) = row?;
                out.extend(key_from_text(&key).map(|key| Progress {
                    key,
                    position_ms,
                    duration_ms,
                    state: if state == "watched" {
                        ProgressState::Watched
                    } else {
                        ProgressState::Partial
                    },
                }));
            }
            Ok(out)
        })
    }

    fn save_progress(&self, id: PlaylistId, progress: &Progress) -> Result<(), StoreError> {
        let progress = progress.clone();
        let limit = i64::try_from(PROGRESS_LIMIT).unwrap_or(i64::MAX);
        self.db
            .post(move |c| {
                let state = match progress.state {
                    ProgressState::Partial => "partial",
                    ProgressState::Watched => "watched",
                };
                let tx = c.transaction()?;
                tx.execute(
                    "INSERT OR REPLACE INTO video_progress \
                     (playlist_id, key, position_ms, duration_ms, state, seq) \
                     VALUES (?1, ?2, ?3, ?4, ?5, (SELECT COALESCE(MAX(seq), 0) + 1 \
                     FROM video_progress WHERE playlist_id = ?1))",
                    params![
                        id.0,
                        progress.key.to_string(),
                        progress.position_ms,
                        progress.duration_ms,
                        state
                    ],
                )?;
                let key = progress.key.to_string();
                marks::mark(&tx, id.0, &Kind::Progress, &key, false)?;
                // Everything from the first row over the limit, newest first.
                let dropped: Vec<String> = tx
                    .prepare(
                        "DELETE FROM video_progress WHERE playlist_id = ?1 AND seq <= \
                         (SELECT seq FROM video_progress WHERE playlist_id = ?1 \
                         ORDER BY seq DESC LIMIT 1 OFFSET ?2) RETURNING key",
                    )?
                    .query_map(params![id.0, limit], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                for key in dropped {
                    marks::forget(&tx, id.0, &Kind::Progress, &key)?;
                }
                tx.commit()
            })
            .map_err(db_err)
    }

    fn delete_progress(&self, id: PlaylistId, key: &ChannelKey) -> Result<(), StoreError> {
        let key = key.to_string();
        self.db
            .post(move |c| {
                let tx = c.transaction()?;
                let deleted = tx.execute(
                    "DELETE FROM video_progress WHERE playlist_id = ?1 AND key = ?2",
                    params![id.0, key],
                )?;
                if deleted > 0 {
                    marks::mark(&tx, id.0, &Kind::Progress, &key, true)?;
                }
                tx.commit()
            })
            .map_err(db_err)
    }

    fn clear_progress(&self, id: PlaylistId) -> Result<(), StoreError> {
        self.db
            .post(move |c| {
                let tx = c.transaction()?;
                tx.execute("DELETE FROM video_progress WHERE playlist_id = ?1", [id.0])?;
                // Part of "clear history", which has its own mark (data-model.md).
                marks::mark_history_cleared(&tx, id.0)?;
                tx.commit()
            })
            .map_err(db_err)
    }

    fn flush(&self, limit: std::time::Duration) -> bool {
        self.db.flush(limit)
    }

    fn hidden_groups(&self, id: PlaylistId) -> Result<HashSet<String>, StoreError> {
        self.call(move |c| {
            let mut stmt =
                c.prepare("SELECT group_norm FROM hidden_groups WHERE playlist_id = ?1")?;
            let rows = stmt.query_map([id.0], |r| r.get::<_, String>(0))?;
            rows.collect()
        })
    }

    fn set_group_hidden(
        &self,
        id: PlaylistId,
        group_norm: &str,
        hidden: bool,
    ) -> Result<(), StoreError> {
        let group = group_norm.to_owned();
        self.call(move |c| {
            let tx = c.transaction()?;
            let changed = if hidden {
                tx.execute(
                    "INSERT OR IGNORE INTO hidden_groups (playlist_id, group_norm) VALUES (?1, ?2)",
                    params![id.0, group],
                )?
            } else {
                tx.execute(
                    "DELETE FROM hidden_groups WHERE playlist_id = ?1 AND group_norm = ?2",
                    params![id.0, group],
                )?
            };
            if changed > 0 {
                marks::mark(&tx, id.0, &Kind::HiddenGroup, &group, !hidden)?;
            }
            tx.commit()
        })
    }

    fn settings(&self) -> Result<Settings, StoreError> {
        let defaults = Settings::defaults(self.locale.as_deref());
        self.call(move |c| {
            let get = |key: &str| -> rusqlite::Result<Option<String>> {
                c.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                    r.get(0)
                })
                .optional()
            };
            let language = match get("language")?.as_deref() {
                Some("es") => Language::Es,
                Some("en") => Language::En,
                _ => defaults.language,
            };
            let startup_channel = match get("startup_channel")?.as_deref() {
                Some("last") => StartupChannel::LastWatched,
                Some("none") => StartupChannel::None,
                _ => defaults.startup_channel,
            };
            let active_playlist = get("active_playlist")?
                .and_then(|v| v.parse().ok())
                .map(PlaylistId);
            let insecure_secret_warning_shown =
                get("insecure_secret_warning_shown")?.as_deref() == Some("1");
            let update_check = get("update_check")?.as_deref() == Some("1");
            let update_checked_at = get("update_checked_at")?
                .and_then(|v| v.parse().ok())
                .map(Timestamp::from_millis);
            let update_notified_version =
                get("update_notified_version")?.and_then(|v| v.parse().ok());
            let device_name = get("device_name")?;
            let sharing = get("sharing")?.as_deref() == Some("1");
            Ok(Settings {
                device_name,
                sharing,
                language,
                startup_channel,
                active_playlist,
                insecure_secret_warning_shown,
                update_check,
                update_checked_at,
                update_notified_version,
            })
        })
    }

    fn save_settings(&self, settings: &Settings) -> Result<(), StoreError> {
        let s = settings.clone();
        self.call(move |c| {
            let tx = c.transaction()?;
            let put = |key: &str, value: Option<String>| -> rusqlite::Result<()> {
                match value {
                    Some(v) => tx.execute(
                        "INSERT INTO settings (key, value) VALUES (?1, ?2) \
                         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                        [key, &v],
                    ),
                    None => tx.execute("DELETE FROM settings WHERE key = ?1", [key]),
                }
                .map(drop)
            };
            put("language", Some(s.language.code().to_owned()))?;
            put(
                "startup_channel",
                Some(match s.startup_channel {
                    StartupChannel::None => "none".to_owned(),
                    StartupChannel::LastWatched => "last".to_owned(),
                }),
            )?;
            put(
                "active_playlist",
                s.active_playlist.map(|id| id.0.to_string()),
            )?;
            put("update_check", s.update_check.then(|| "1".to_owned()))?;
            put(
                "update_checked_at",
                s.update_checked_at.map(|at| at.as_millis().to_string()),
            )?;
            put(
                "update_notified_version",
                s.update_notified_version.map(|v| v.to_string()),
            )?;
            put("device_name", s.device_name.clone())?;
            put("sharing", s.sharing.then(|| "1".to_owned()))?;
            put(
                "insecure_secret_warning_shown",
                Some(
                    if s.insecure_secret_warning_shown {
                        "1"
                    } else {
                        "0"
                    }
                    .to_owned(),
                ),
            )?;
            tx.commit()
        })
    }
}

/// 1 if the playlist is there: a change that changes nothing is not "not found".
fn tx_count(c: &rusqlite::Connection, id: i64) -> rusqlite::Result<usize> {
    c.query_row("SELECT COUNT(*) FROM playlists WHERE id = ?1", [id], |r| {
        r.get::<_, i64>(0)
    })
    .map(|n| usize::from(n > 0))
}

/// Stamps what differs between the favorites there were and the new ones.
fn mark_favorites(
    c: &rusqlite::Connection,
    playlist: i64,
    before: &[(String, String)],
    after: &[Favorite],
) -> rusqlite::Result<()> {
    let mut new: Vec<&Favorite> = after.iter().collect();
    new.sort_by_key(|f| f.position);
    let keys: Vec<String> = new.iter().map(|f| f.key.to_string()).collect();
    for (key, _) in before.iter().filter(|(key, _)| !keys.contains(key)) {
        marks::mark(c, playlist, &Kind::Favorite, key, true)?;
    }
    for (key, favorite) in keys.iter().zip(&new) {
        let same = before
            .iter()
            .any(|(k, name)| k == key && *name == favorite.last_known_name);
        if !same {
            marks::mark(c, playlist, &Kind::Favorite, key, false)?;
        }
    }
    if before.iter().map(|b| &b.0).ne(keys.iter()) {
        marks::mark(c, playlist, &Kind::FavoriteOrder, "", false)?;
    }
    Ok(())
}

/// Path of the binary snapshot of a playlist.
pub(crate) fn snapshot_path(dir: &Path, id: PlaylistId) -> PathBuf {
    dir.join("snapshots").join(format!("{}.bin", id.0))
}
