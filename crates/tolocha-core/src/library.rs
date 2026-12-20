//! Playlist library: add, load, refresh and remove playlists (contracts/core-services.md;
//! FR-001…FR-010). Every call here does I/O and runs on a worker thread, never on the UI thread.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;

use crate::m3u::M3uParser;
use crate::model::{
    LoadError, LoadOutcome, PlaylistId, PlaylistName, PlaylistNameError, PlaylistSource,
    RefreshPolicy,
};
use crate::ports::{
    CancelToken, Clock, FetchError, FetchRequest, Fetcher, PlaylistDraft, SecretBackend,
    SecretError, SecretStore, Store, StoreError, StoredPlaylist, StoredSource,
};
use crate::snapshot::PlaylistSnapshot;

const READ_CHUNK: usize = 64 * 1024;
const FALLBACK_NAME: &str = "Lista";

/// What the user entered in the playlist form.
#[derive(Debug, Clone)]
pub struct NewPlaylist {
    /// `None` proposes a name from the file name or the domain.
    pub name: Option<String>,
    pub source: PlaylistSource,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
    /// `None` uses the default for the source kind (data-model.md Playlist.refresh).
    pub refresh: Option<RefreshPolicy>,
}

impl NewPlaylist {
    pub fn new(source: PlaylistSource) -> Self {
        Self {
            name: None,
            source,
            user_agent: None,
            referrer: None,
            refresh: None,
        }
    }

    #[must_use]
    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }
}

/// Bytes read so far; sent while loading so the UI can show progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadProgress {
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AddError {
    #[error("invalid name: {0}")]
    InvalidName(PlaylistNameError),
    #[error("a playlist with that name already exists")]
    DuplicateName,
    #[error("could not load the playlist: {0}")]
    Load(LoadError),
    #[error(transparent)]
    Store(StoreError),
    #[error(transparent)]
    Secret(SecretError),
}

/// A playlist that was added.
#[derive(Debug, Clone)]
pub struct Added {
    pub id: PlaylistId,
    pub snapshot: Arc<PlaylistSnapshot>,
    pub outcome: LoadOutcome,
    /// The credentials went to the owner-only file and the user has not been told yet (FR-046).
    pub show_insecure_secret_warning: bool,
}

/// Result of reloading a playlist.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub snapshot: Arc<PlaylistSnapshot>,
    /// `false` when the content hash matched and the previous snapshot was kept.
    pub changed: bool,
}

pub struct Library {
    store: Arc<dyn Store>,
    secrets: Arc<dyn SecretStore>,
    fetcher: Arc<dyn Fetcher>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Library").finish_non_exhaustive()
    }
}

impl Library {
    pub fn new(
        store: Arc<dyn Store>,
        secrets: Arc<dyn SecretStore>,
        fetcher: Arc<dyn Fetcher>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            store,
            secrets,
            fetcher,
            clock,
        }
    }

    /// Loads the source and, only if it parses, saves the playlist, its secret and its snapshot.
    pub fn add(
        &self,
        new: NewPlaylist,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(LoadProgress),
    ) -> Result<Added, AddError> {
        let existing = self.store.playlists().map_err(AddError::Store)?;
        let taken: Vec<String> = existing.iter().map(|p| p.name.uniqueness_key()).collect();
        let name = match new.name.as_deref() {
            Some(raw) => {
                let name = PlaylistName::new(raw).map_err(AddError::InvalidName)?;
                if taken.contains(&name.uniqueness_key()) {
                    return Err(AddError::DuplicateName);
                }
                name
            }
            None => propose_name(&new.source, &taken),
        };

        let (snapshot, hash) = self
            .read(
                &new.source,
                new.user_agent.as_deref(),
                new.referrer.as_deref(),
                cancel,
                progress,
            )
            .map_err(AddError::Load)?;

        let now = self.clock.now();
        let has_secret = new.source.has_secret();
        let draft = PlaylistDraft {
            id: None,
            name,
            source: stored_source(&new.source),
            user_agent: new.user_agent,
            referrer: new.referrer,
            refresh: new
                .refresh
                .unwrap_or_else(|| RefreshPolicy::default_for(&new.source)),
            last_used_at: now,
        };
        let id = self.store.upsert_playlist(&draft).map_err(|e| match e {
            StoreError::DuplicateName => AddError::DuplicateName,
            other => AddError::Store(other),
        })?;

        if let PlaylistSource::Url { url } = &new.source
            && has_secret
            && let Err(err) = self.secrets.put(id, url)
        {
            let _ = self.store.delete_playlist(id);
            return Err(AddError::Secret(err));
        }
        self.store
            .save_snapshot(id, &snapshot)
            .map_err(AddError::Store)?;
        let outcome = snapshot.report.clone();
        self.store
            .record_load(id, &outcome, Some(now), Some(hash))
            .map_err(AddError::Store)?;

        let show_insecure_secret_warning = has_secret
            && self.secrets.kind() == SecretBackend::OwnerOnlyFile
            && self
                .mark_insecure_warning_shown()
                .map_err(AddError::Store)?;
        Ok(Added {
            id,
            snapshot: Arc::new(snapshot),
            outcome,
            show_insecure_secret_warning,
        })
    }

    /// Reloads a playlist from its source. On failure the previous snapshot stays in place.
    pub fn load(
        &self,
        id: PlaylistId,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(LoadProgress),
    ) -> Result<Loaded, LoadError> {
        let row = self.playlist(id)?;
        let result = self.resolve(&row).and_then(|source| {
            self.read(
                &source,
                row.user_agent.as_deref(),
                row.referrer.as_deref(),
                cancel,
                progress,
            )
        });
        let now = self.clock.now();
        match result {
            Ok((snapshot, hash)) => {
                let cached = (row.content_hash == Some(hash))
                    .then(|| self.store.load_snapshot(id).ok().flatten())
                    .flatten();
                let (snapshot, changed) = match cached {
                    Some(previous) => (previous, false),
                    None => {
                        self.store
                            .save_snapshot(id, &snapshot)
                            .map_err(|_| LoadError::Io)?;
                        (snapshot, true)
                    }
                };
                self.store
                    .record_load(id, &snapshot.report, Some(now), Some(hash))
                    .map_err(|_| LoadError::Io)?;
                Ok(Loaded {
                    snapshot: Arc::new(snapshot),
                    changed,
                })
            }
            Err(reason) => {
                let outcome = LoadOutcome::Failed {
                    reason: reason.clone(),
                    at: now,
                };
                let _ = self.store.record_load(id, &outcome, None, None);
                Err(reason)
            }
        }
    }

    /// The last valid snapshot, from the cache, without touching the source.
    pub fn cached_snapshot(
        &self,
        id: PlaylistId,
    ) -> Result<Option<Arc<PlaylistSnapshot>>, StoreError> {
        Ok(self.store.load_snapshot(id)?.map(Arc::new))
    }

    /// Removes the playlist, everything that depends on it and its secret.
    pub fn remove(&self, id: PlaylistId) -> Result<(), StoreError> {
        self.store.delete_playlist(id)?;
        self.secrets
            .delete(id)
            .map_err(|e| StoreError::Io(e.to_string()))
    }

    fn playlist(&self, id: PlaylistId) -> Result<StoredPlaylist, LoadError> {
        self.store
            .playlists()
            .map_err(|_| LoadError::Io)?
            .into_iter()
            .find(|p| p.id == id)
            .ok_or(LoadError::Io)
    }

    /// Rebuilds the full source, taking the URL from the secret store when needed.
    fn resolve(&self, row: &StoredPlaylist) -> Result<PlaylistSource, LoadError> {
        Ok(match &row.source {
            StoredSource::Url { url: Some(url), .. } => PlaylistSource::Url { url: url.clone() },
            StoredSource::Url { url: None, .. } => PlaylistSource::Url {
                url: self
                    .secrets
                    .get(row.id)
                    .ok()
                    .flatten()
                    .ok_or(LoadError::Io)?,
            },
            StoredSource::File { path } => PlaylistSource::File { path: path.clone() },
            StoredSource::ImportedFile {
                original_name,
                stored,
            } => PlaylistSource::ImportedFile {
                original_name: original_name.clone(),
                stored: stored.clone(),
            },
        })
    }

    /// Streams the source through the parser and the content hash at the same time.
    fn read(
        &self,
        source: &PlaylistSource,
        user_agent: Option<&str>,
        referrer: Option<&str>,
        cancel: &CancelToken,
        progress: &mut dyn FnMut(LoadProgress),
    ) -> Result<(PlaylistSnapshot, [u8; 32]), LoadError> {
        let mut reader: Box<dyn Read + Send> = match source {
            PlaylistSource::Url { url } => {
                let req = FetchRequest {
                    url: url.clone(),
                    user_agent: user_agent.map(str::to_owned),
                    referrer: referrer.map(str::to_owned),
                };
                self.fetcher.open(&req, cancel).map_err(fetch_error)?
            }
            PlaylistSource::File { path } | PlaylistSource::ImportedFile { stored: path, .. } => {
                Box::new(File::open(path).map_err(|_| LoadError::Io)?)
            }
        };
        let mut parser = M3uParser::new();
        let mut hasher = blake3::Hasher::new();
        let mut buf = vec![0u8; READ_CHUNK];
        let mut bytes = 0u64;
        loop {
            if cancel.is_cancelled() {
                return Err(LoadError::Cancelled);
            }
            let n = match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(err) => return Err(read_error(&err, cancel)),
            };
            hasher.update(&buf[..n]);
            parser.feed(&buf[..n]);
            if let Some(rejection) = parser.rejection() {
                return Err(rejection.clone());
            }
            bytes += n as u64;
            progress(LoadProgress { bytes });
        }
        let snapshot = parser.finish()?;
        Ok((snapshot, *hasher.finalize().as_bytes()))
    }

    /// Returns `true` the first time only.
    fn mark_insecure_warning_shown(&self) -> Result<bool, StoreError> {
        let mut settings = self.store.settings()?;
        if settings.insecure_secret_warning_shown {
            return Ok(false);
        }
        settings.insecure_secret_warning_shown = true;
        self.store.save_settings(&settings)?;
        Ok(true)
    }
}

fn fetch_error(err: FetchError) -> LoadError {
    match err {
        FetchError::Unreachable => LoadError::Unreachable,
        FetchError::Timeout => LoadError::Timeout,
        FetchError::HttpStatus(code) => LoadError::HttpStatus(code),
        FetchError::Io => LoadError::Io,
        FetchError::Cancelled => LoadError::Cancelled,
    }
}

fn read_error(err: &io::Error, cancel: &CancelToken) -> LoadError {
    if cancel.is_cancelled() {
        LoadError::Cancelled
    } else if err.kind() == io::ErrorKind::TimedOut {
        LoadError::Timeout
    } else {
        LoadError::Io
    }
}

/// The persisted form: a URL with credentials is kept only in redacted form (FR-046).
pub fn stored_source(source: &PlaylistSource) -> StoredSource {
    match source {
        PlaylistSource::Url { url } => {
            let has_secret = url.has_credentials();
            StoredSource::Url {
                url: (!has_secret).then(|| url.clone()),
                redacted: url.redacted(),
                has_secret,
            }
        }
        PlaylistSource::File { path } => StoredSource::File { path: path.clone() },
        PlaylistSource::ImportedFile {
            original_name,
            stored,
        } => StoredSource::ImportedFile {
            original_name: original_name.clone(),
            stored: stored.clone(),
        },
    }
}

/// A name from the file name or the domain, made unique with " (2)", " (3)"…
pub fn propose_name(source: &PlaylistSource, taken: &[String]) -> PlaylistName {
    let base = match source {
        PlaylistSource::Url { url } => host_of(url.expose()),
        PlaylistSource::File { path } => stem(path),
        PlaylistSource::ImportedFile { original_name, .. } => stem(Path::new(original_name)),
    };
    let base: String = match base.trim() {
        "" => FALLBACK_NAME.to_owned(),
        b => b.chars().take(70).collect(),
    };
    (1u32..)
        .map(|n| {
            if n == 1 {
                base.clone()
            } else {
                format!("{base} ({n})")
            }
        })
        .filter_map(|candidate| PlaylistName::new(candidate).ok())
        .find(|name| !taken.contains(&name.uniqueness_key()))
        .unwrap_or_else(fallback_name)
}

#[allow(clippy::expect_used)] // A non-empty constant shorter than the limit is always valid.
fn fallback_name() -> PlaylistName {
    PlaylistName::new(FALLBACK_NAME).expect("valid constant name")
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = match host_port.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => host,
        _ => host_port,
    };
    host.strip_prefix("www.").unwrap_or(host).to_lowercase()
}
