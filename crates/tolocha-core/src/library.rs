//! Playlist library: add, load, refresh and remove playlists (contracts/core-services.md;
//! FR-001…FR-010). Every call here does I/O and runs on a worker thread, never on the UI thread.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;

use crate::guide::schedule::{GuideState, after_attempt};
use crate::guide::{GuideError, GuideOutcome};
use crate::m3u::M3uParser;
use crate::model::{
    GuideMode, LoadError, LoadOutcome, PlaylistId, PlaylistName, PlaylistNameError, PlaylistSource,
    RefreshPolicy,
};
use crate::ports::{
    CancelToken, Clock, FetchError, FetchRequest, Fetcher, GuideInfo, GuideStore, PlaylistDraft,
    SecretBackend, SecretError, SecretId, SecretStore, Store, StoreError, StoredPlaylist,
    StoredSource, StoredUrl,
};
use crate::redact::SecretUrl;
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
    pub guide: GuideChoice,
}

/// What the form says about the guide (FR-001).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GuideChoice {
    /// The one the playlist declares, if any.
    #[default]
    Declared,
    Custom(SecretUrl),
    /// Keeps the address already given.
    KeepCustom,
    Off,
}

impl GuideChoice {
    fn mode(&self) -> GuideMode {
        match self {
            Self::Declared => GuideMode::Auto,
            Self::Custom(_) | Self::KeepCustom => GuideMode::Custom,
            Self::Off => GuideMode::Off,
        }
    }
}

impl NewPlaylist {
    pub fn new(source: PlaylistSource) -> Self {
        Self {
            name: None,
            source,
            user_agent: None,
            referrer: None,
            refresh: None,
            guide: GuideChoice::Declared,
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

/// Changes to a playlist from the manager (FR-006).
#[derive(Debug, Clone)]
pub struct PlaylistEdit {
    pub name: String,
    /// `None` keeps the current source.
    pub source: Option<PlaylistSource>,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
    pub refresh: RefreshPolicy,
    /// `None` keeps the current choice.
    pub guide: Option<GuideChoice>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ManageError {
    #[error("invalid name: {0}")]
    InvalidName(PlaylistNameError),
    #[error("a playlist with that name already exists")]
    DuplicateName,
    #[error("playlist not found")]
    NotFound,
    #[error(transparent)]
    Store(StoreError),
    #[error(transparent)]
    Secret(SecretError),
}

impl From<StoreError> for ManageError {
    fn from(err: StoreError) -> Self {
        match err {
            StoreError::DuplicateName => Self::DuplicateName,
            StoreError::NotFound => Self::NotFound,
            other => Self::Store(other),
        }
    }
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

        let (snapshot, hash, declared) = self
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
            guide_mode: new.guide.mode(),
            guide_custom: match &new.guide {
                GuideChoice::Custom(url) => Some(stored_url(url)),
                _ => None,
            },
        };
        let id = self.store.upsert_playlist(&draft).map_err(|e| match e {
            StoreError::DuplicateName => AddError::DuplicateName,
            other => AddError::Store(other),
        })?;

        if let PlaylistSource::Url { url } = &new.source
            && has_secret
            && let Err(err) = self.secrets.put(SecretId::Playlist(id), url)
        {
            let _ = self.store.delete_playlist(id);
            return Err(AddError::Secret(err));
        }
        if let GuideChoice::Custom(url) = &new.guide
            && url.has_credentials()
            && let Err(err) = self.secrets.put(SecretId::Guide(id), url)
        {
            let _ = self.remove(id);
            return Err(AddError::Secret(err));
        }
        let guide_secret = matches!(&new.guide, GuideChoice::Custom(url) if url.has_credentials());
        if has_secret || guide_secret {
            // Marked as changed again: a device it is shared with may have been told of it
            // before its address was in the secret store.
            let again = PlaylistDraft {
                id: Some(id),
                ..draft
            };
            self.store
                .upsert_playlist(&again)
                .map_err(AddError::Store)?;
        }
        // Without it there is just no guide until the next load.
        let _ = self.save_declared(id, None, declared.as_ref());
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
            Ok((snapshot, hash, declared)) => {
                let _ = self.save_declared(id, row.guide.declared.as_ref(), declared.as_ref());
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

    pub fn playlists(&self) -> Result<Vec<StoredPlaylist>, StoreError> {
        self.store.playlists()
    }

    /// Renames a playlist; names stay unique without distinguishing case.
    pub fn rename(&self, id: PlaylistId, raw: &str) -> Result<(), ManageError> {
        let row = self.row(id)?;
        let edit = PlaylistEdit {
            name: raw.to_owned(),
            source: None,
            user_agent: row.user_agent.clone(),
            referrer: row.referrer.clone(),
            refresh: row.refresh,
            guide: None,
        };
        self.edit(id, edit).map(drop)
    }

    pub fn set_refresh(&self, id: PlaylistId, refresh: RefreshPolicy) -> Result<(), ManageError> {
        let row = self.row(id)?;
        let edit = PlaylistEdit {
            name: row.name.as_str().to_owned(),
            source: None,
            user_agent: row.user_agent.clone(),
            referrer: row.referrer.clone(),
            refresh,
            guide: None,
        };
        self.edit(id, edit).map(drop)
    }

    /// Saves the changes. Returns `true` when the source changed and the playlist must be
    /// reloaded (the previous snapshot stays until then).
    pub fn edit(&self, id: PlaylistId, edit: PlaylistEdit) -> Result<bool, ManageError> {
        let playlists = self.store.playlists()?;
        let row = playlists
            .iter()
            .find(|p| p.id == id)
            .ok_or(ManageError::NotFound)?;
        let name = PlaylistName::new(&edit.name).map_err(ManageError::InvalidName)?;
        if playlists
            .iter()
            .any(|p| p.id != id && p.name.uniqueness_key() == name.uniqueness_key())
        {
            return Err(ManageError::DuplicateName);
        }
        let (source, source_changed) = match &edit.source {
            Some(new) => {
                let stored = stored_source(new);
                let changed = stored != row.source || new.has_secret();
                (stored, changed)
            }
            None => (row.source.clone(), false),
        };
        if let Some(new) = &edit.source {
            match new {
                PlaylistSource::Url { url } if new.has_secret() => {
                    self.secrets
                        .put(SecretId::Playlist(id), url)
                        .map_err(ManageError::Secret)?;
                }
                _ => self
                    .secrets
                    .delete(SecretId::Playlist(id))
                    .map_err(ManageError::Secret)?,
            }
        }
        let (guide_mode, guide_custom) = match &edit.guide {
            None => (row.guide.mode, row.guide.custom.clone()),
            Some(GuideChoice::Custom(url)) => {
                if url.has_credentials() {
                    self.secrets
                        .put(SecretId::Guide(id), url)
                        .map_err(ManageError::Secret)?;
                } else {
                    self.secrets
                        .delete(SecretId::Guide(id))
                        .map_err(ManageError::Secret)?;
                }
                (GuideMode::Custom, Some(stored_url(url)))
            }
            // The address given is kept, so that it can be chosen again.
            Some(choice) => (choice.mode(), row.guide.custom.clone()),
        };
        let draft = PlaylistDraft {
            id: Some(id),
            name,
            source,
            user_agent: edit.user_agent,
            referrer: edit.referrer,
            refresh: edit.refresh,
            last_used_at: row.last_used_at,
            guide_mode,
            guide_custom,
        };
        self.store.upsert_playlist(&draft)?;
        // Another address has not been tried yet.
        if guide_mode != row.guide.mode || draft.guide_custom != row.guide.custom {
            let fresh = GuideInfo {
                outcome: row.guide.outcome,
                ..GuideInfo::default()
            };
            self.store.record_guide(id, &fresh)?;
        }
        Ok(source_changed)
    }

    /// Makes `id` the active playlist (FR-009).
    pub fn activate(&self, id: PlaylistId) -> Result<(), ManageError> {
        self.row(id)?;
        self.store.touch_used(id, self.clock.now())?;
        let mut settings = self.store.settings()?;
        settings.active_playlist = Some(id);
        self.store.save_settings(&settings)?;
        Ok(())
    }

    /// Deletes a playlist with its personal data and secret. Returns the active playlist
    /// afterwards: unchanged, or the most recently used one when the active was deleted.
    pub fn delete(&self, id: PlaylistId) -> Result<Option<PlaylistId>, ManageError> {
        self.remove(id)?;
        let mut settings = self.store.settings()?;
        let remaining = self.store.playlists()?;
        let still_active = settings
            .active_playlist
            .filter(|active| remaining.iter().any(|p| p.id == *active));
        let active = still_active.or_else(|| {
            remaining
                .iter()
                .max_by_key(|p| (p.last_used_at, p.id))
                .map(|p| p.id)
        });
        if active != settings.active_playlist {
            settings.active_playlist = active;
            self.store.save_settings(&settings)?;
        }
        Ok(active)
    }

    fn row(&self, id: PlaylistId) -> Result<StoredPlaylist, ManageError> {
        self.store
            .playlists()?
            .into_iter()
            .find(|p| p.id == id)
            .ok_or(ManageError::NotFound)
    }

    /// Removes the playlist, everything that depends on it and its secret.
    pub fn remove(&self, id: PlaylistId) -> Result<(), StoreError> {
        self.store.delete_playlist(id)?;
        for secret in SecretId::of_playlist(id) {
            self.secrets
                .delete(secret)
                .map_err(|e| StoreError::Io(e.to_string()))?;
        }
        Ok(())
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
                    .get(SecretId::Playlist(row.id))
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
    ) -> Result<(PlaylistSnapshot, [u8; 32], Option<SecretUrl>), LoadError> {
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
        let declared = parser.guide_url().map(SecretUrl::new);
        let snapshot = parser.finish()?;
        Ok((snapshot, *hasher.finalize().as_bytes(), declared))
    }

    /// Keeps what the header declares, its credentials in the secret store.
    fn save_declared(
        &self,
        id: PlaylistId,
        before: Option<&StoredUrl>,
        declared: Option<&SecretUrl>,
    ) -> Result<(), ManageError> {
        let stored = declared.map(stored_url);
        let secret = SecretId::DeclaredGuide(id);
        match declared {
            // Compared whole: the redacted form hides a change of password.
            Some(url) if url.has_credentials() => {
                if self
                    .secrets
                    .get(secret)
                    .map_err(ManageError::Secret)?
                    .as_ref()
                    != Some(url)
                {
                    self.secrets.put(secret, url).map_err(ManageError::Secret)?;
                }
            }
            _ if before.is_some_and(|b| b.has_secret) => {
                self.secrets.delete(secret).map_err(ManageError::Secret)?;
            }
            _ => {}
        }
        if before != stored.as_ref() {
            self.store.set_declared_guide(id, stored.as_ref())?;
        }
        Ok(())
    }

    /// From the settings: on keeps the address the user had given, if any.
    pub fn set_guide_on(&self, id: PlaylistId, on: bool) -> Result<(), ManageError> {
        let row = self.row(id)?;
        let mode = match (on, &row.guide.custom) {
            (false, _) => GuideMode::Off,
            (true, Some(_)) => GuideMode::Custom,
            (true, None) => GuideMode::Auto,
        };
        Ok(self.store.set_guide_mode(id, mode)?)
    }

    /// The answer to the one offer of the guide a playlist declares.
    pub fn answer_guide_offer(&self, id: PlaylistId, accept: bool) -> Result<(), ManageError> {
        let mode = if accept {
            GuideMode::Auto
        } else {
            GuideMode::Off
        };
        Ok(self.store.set_guide_mode(id, mode)?)
    }

    /// For file playlists saved before the guide existed: reads the header of the file, without
    /// loading the playlist again (research.md R-60).
    pub fn read_declared_guides(&self) -> Result<(), StoreError> {
        for row in self.store.playlists()? {
            let (StoredSource::File { path } | StoredSource::ImportedFile { stored: path, .. }) =
                &row.source
            else {
                continue;
            };
            if row.guide.mode != GuideMode::Ask || row.guide.declared.is_some() {
                continue;
            }
            let mut head = Vec::new();
            let Ok(file) = File::open(path) else { continue };
            if file.take(READ_CHUNK as u64).read_to_end(&mut head).is_err() {
                continue;
            }
            let mut parser = M3uParser::new();
            parser.feed(&head);
            let declared = parser.guide_url().map(SecretUrl::new);
            if declared.is_some() {
                let _ = self.save_declared(row.id, None, declared.as_ref());
            }
        }
        Ok(())
    }

    /// Downloads the guide of a playlist and replaces the stored one. `None`, without
    /// connecting, if it is off, undecided or has no address. A failure is only noted.
    pub fn load_guide(
        &self,
        id: PlaylistId,
        guides: &dyn GuideStore,
        lang: &str,
        cancel: &CancelToken,
    ) -> Result<Option<GuideOutcome>, StoreError> {
        let Some(row) = self.store.playlists()?.into_iter().find(|p| p.id == id) else {
            return Ok(None);
        };
        let Some(url) = self.guide_address(&row) else {
            return Ok(None);
        };
        let channels: Vec<(Option<String>, String)> = self
            .store
            .load_snapshot(id)?
            .map(|snapshot| {
                snapshot
                    .channels
                    .iter()
                    .map(|c| (c.tvg_id.clone(), c.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let request = FetchRequest {
            url,
            user_agent: row.user_agent.clone(),
            referrer: row.referrer.clone(),
        };
        let now = self.clock.now();
        let result = self
            .fetcher
            .open(&request, cancel)
            .map_err(guide_fetch_error)
            .and_then(|reader| guides.replace(id, &channels, reader, lang, now.as_millis() / 1000));
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let mut state = guide_state(&row.guide);
        after_attempt(&mut state, result.is_ok(), now);
        let outcome = match result {
            Ok(summary) => GuideOutcome::Ok(summary),
            Err(err) => GuideOutcome::Failed(err),
        };
        let guide = GuideInfo {
            success_at: state.success_at,
            attempted_at: state.attempted_at,
            attempts: state.attempts,
            outcome: Some(outcome),
            ..row.guide
        };
        self.store.record_guide(id, &guide)?;
        Ok(Some(outcome))
    }

    /// The address to download, only if the guide is turned on.
    fn guide_address(&self, row: &StoredPlaylist) -> Option<SecretUrl> {
        let secret = match row.guide.mode {
            GuideMode::Auto => SecretId::DeclaredGuide(row.id),
            GuideMode::Custom => SecretId::Guide(row.id),
            GuideMode::Ask | GuideMode::Off => return None,
        };
        let stored = row.guide.address()?;
        match &stored.url {
            Some(url) => Some(url.clone()),
            None => self.secrets.get(secret).ok().flatten(),
        }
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

/// The persisted form of a guide address.
pub fn stored_url(url: &SecretUrl) -> StoredUrl {
    let has_secret = url.has_credentials();
    StoredUrl {
        url: (!has_secret).then(|| url.clone()),
        redacted: url.redacted(),
        has_secret,
    }
}

/// What the scheduler needs from a playlist row.
pub fn guide_state(guide: &GuideInfo) -> GuideState {
    GuideState {
        mode: guide.mode,
        has_url: guide.address().is_some(),
        success_at: guide.success_at,
        attempted_at: guide.attempted_at,
        attempts: guide.attempts,
    }
}

fn guide_fetch_error(err: FetchError) -> GuideError {
    match err {
        FetchError::Unreachable => GuideError::Unreachable,
        FetchError::Timeout => GuideError::Timeout,
        FetchError::HttpStatus(code) => GuideError::HttpStatus(code),
        FetchError::Certificate(problem) => GuideError::Certificate(problem),
        FetchError::Io => GuideError::Io,
        FetchError::Cancelled => GuideError::Cancelled,
    }
}

fn fetch_error(err: FetchError) -> LoadError {
    match err {
        FetchError::Unreachable => LoadError::Unreachable,
        FetchError::Timeout => LoadError::Timeout,
        FetchError::HttpStatus(code) => LoadError::HttpStatus(code),
        FetchError::Certificate(problem) => LoadError::Certificate(problem),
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
