//! In-memory test doubles for the ports (feature `testing`).

use std::collections::{HashMap, HashSet};
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::identity::ChannelKey;
use crate::model::{Favorite, HistoryEntry, LoadOutcome, PlaylistId, Settings, Timestamp};
use crate::ports::{
    CancelToken, Clock, FetchError, FetchRequest, Fetcher, LogoCache, LogoLookup, PlaylistDraft,
    SecretBackend, SecretError, SecretStore, Store, StoreError, StoredPlaylist, SystemLocale,
};
use crate::progress::{PROGRESS_LIMIT, Progress};
use crate::redact::SecretUrl;
use crate::snapshot::PlaylistSnapshot;
use crate::tracks::TrackChoice;

/// Maximum history entries per playlist (data-model.md HistoryEntry).
pub use crate::history::HISTORY_LIMIT;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

// ---------------------------------------------------------------------------------------------

#[derive(Debug, Default)]
struct MemStoreInner {
    next_id: i64,
    playlists: Vec<StoredPlaylist>,
    snapshots: HashMap<PlaylistId, PlaylistSnapshot>,
    favorites: HashMap<PlaylistId, Vec<Favorite>>,
    history: HashMap<PlaylistId, Vec<HistoryEntry>>,
    hidden: HashMap<PlaylistId, HashSet<String>>,
    tracks: HashMap<(PlaylistId, ChannelKey), TrackChoice>,
    /// Oldest first.
    progress: HashMap<PlaylistId, Vec<Progress>>,
    settings: Option<Settings>,
}

/// In-memory [`Store`] with the same rules as the SQLite one.
#[derive(Debug)]
pub struct MemStore {
    inner: Mutex<MemStoreInner>,
    locale: Option<String>,
}

impl MemStore {
    pub fn new(locale: Option<&str>) -> Self {
        Self {
            inner: Mutex::default(),
            locale: locale.map(str::to_owned),
        }
    }
}

impl Default for MemStore {
    fn default() -> Self {
        Self::new(Some("es-ES"))
    }
}

impl Store for MemStore {
    fn playlists(&self) -> Result<Vec<StoredPlaylist>, StoreError> {
        Ok(lock(&self.inner).playlists.clone())
    }

    fn upsert_playlist(&self, draft: &PlaylistDraft) -> Result<PlaylistId, StoreError> {
        let mut inner = lock(&self.inner);
        let key = draft.name.uniqueness_key();
        let clash = inner
            .playlists
            .iter()
            .any(|p| p.name.uniqueness_key() == key && Some(p.id) != draft.id);
        if clash {
            return Err(StoreError::DuplicateName);
        }
        match draft.id {
            Some(id) => {
                let row = inner
                    .playlists
                    .iter_mut()
                    .find(|p| p.id == id)
                    .ok_or(StoreError::NotFound)?;
                row.name = draft.name.clone();
                row.source = draft.source.clone();
                row.user_agent = draft.user_agent.clone();
                row.referrer = draft.referrer.clone();
                row.refresh = draft.refresh;
                row.last_used_at = draft.last_used_at;
                Ok(id)
            }
            None => {
                inner.next_id += 1;
                let id = PlaylistId(inner.next_id);
                inner.playlists.push(StoredPlaylist {
                    id,
                    name: draft.name.clone(),
                    source: draft.source.clone(),
                    user_agent: draft.user_agent.clone(),
                    referrer: draft.referrer.clone(),
                    refresh: draft.refresh,
                    last_success_at: None,
                    last_attempt: None,
                    last_used_at: draft.last_used_at,
                    content_hash: None,
                });
                Ok(id)
            }
        }
    }

    fn delete_playlist(&self, id: PlaylistId) -> Result<(), StoreError> {
        let mut inner = lock(&self.inner);
        let before = inner.playlists.len();
        inner.playlists.retain(|p| p.id != id);
        if inner.playlists.len() == before {
            return Err(StoreError::NotFound);
        }
        inner.snapshots.remove(&id);
        inner.favorites.remove(&id);
        inner.history.remove(&id);
        inner.progress.remove(&id);
        inner.hidden.remove(&id);
        inner.tracks.retain(|(playlist, _), _| *playlist != id);
        Ok(())
    }

    fn record_load(
        &self,
        id: PlaylistId,
        outcome: &LoadOutcome,
        success_at: Option<Timestamp>,
        content_hash: Option<[u8; 32]>,
    ) -> Result<(), StoreError> {
        let mut inner = lock(&self.inner);
        let row = inner
            .playlists
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(StoreError::NotFound)?;
        row.last_attempt = Some(outcome.clone());
        if success_at.is_some() {
            row.last_success_at = success_at;
            row.content_hash = content_hash;
        }
        Ok(())
    }

    fn touch_used(&self, id: PlaylistId, at: Timestamp) -> Result<(), StoreError> {
        let mut inner = lock(&self.inner);
        let row = inner
            .playlists
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(StoreError::NotFound)?;
        row.last_used_at = at;
        Ok(())
    }

    fn load_snapshot(&self, id: PlaylistId) -> Result<Option<PlaylistSnapshot>, StoreError> {
        Ok(lock(&self.inner).snapshots.get(&id).cloned())
    }

    fn save_snapshot(&self, id: PlaylistId, snapshot: &PlaylistSnapshot) -> Result<(), StoreError> {
        lock(&self.inner).snapshots.insert(id, snapshot.clone());
        Ok(())
    }

    fn favorites(&self, id: PlaylistId) -> Result<Vec<Favorite>, StoreError> {
        let mut favs = lock(&self.inner)
            .favorites
            .get(&id)
            .cloned()
            .unwrap_or_default();
        favs.sort_by_key(|f| f.position);
        Ok(favs)
    }

    fn set_favorites(&self, id: PlaylistId, favorites: &[Favorite]) -> Result<(), StoreError> {
        lock(&self.inner).favorites.insert(id, favorites.to_vec());
        Ok(())
    }

    fn track_choice(&self, id: PlaylistId, key: &ChannelKey) -> Result<TrackChoice, StoreError> {
        let inner = lock(&self.inner);
        Ok(inner
            .tracks
            .get(&(id, key.clone()))
            .cloned()
            .unwrap_or_default())
    }

    fn set_track_choice(
        &self,
        id: PlaylistId,
        key: &ChannelKey,
        choice: &TrackChoice,
    ) -> Result<(), StoreError> {
        let mut inner = lock(&self.inner);
        inner.tracks.insert((id, key.clone()), choice.clone());
        Ok(())
    }

    fn record_play(
        &self,
        id: PlaylistId,
        key: &ChannelKey,
        name: &str,
        at: Timestamp,
    ) -> Result<(), StoreError> {
        let mut inner = lock(&self.inner);
        let history = inner.history.entry(id).or_default();
        history.retain(|h| &h.key != key);
        history.insert(
            0,
            HistoryEntry {
                playlist_id: id,
                key: key.clone(),
                played_at: at,
                last_known_name: name.into(),
            },
        );
        history.truncate(HISTORY_LIMIT);
        Ok(())
    }

    fn history(&self, id: PlaylistId) -> Result<Vec<HistoryEntry>, StoreError> {
        Ok(lock(&self.inner)
            .history
            .get(&id)
            .cloned()
            .unwrap_or_default())
    }

    fn clear_history(&self, id: PlaylistId) -> Result<(), StoreError> {
        lock(&self.inner).history.remove(&id);
        Ok(())
    }

    fn progress(&self, id: PlaylistId) -> Result<Vec<Progress>, StoreError> {
        Ok(lock(&self.inner)
            .progress
            .get(&id)
            .cloned()
            .unwrap_or_default())
    }

    fn save_progress(&self, id: PlaylistId, progress: &Progress) -> Result<(), StoreError> {
        let mut inner = lock(&self.inner);
        let rows = inner.progress.entry(id).or_default();
        rows.retain(|p| p.key != progress.key);
        rows.push(progress.clone());
        let excess = rows.len().saturating_sub(PROGRESS_LIMIT);
        rows.drain(..excess);
        Ok(())
    }

    fn delete_progress(&self, id: PlaylistId, key: &ChannelKey) -> Result<(), StoreError> {
        if let Some(rows) = lock(&self.inner).progress.get_mut(&id) {
            rows.retain(|p| p.key != *key);
        }
        Ok(())
    }

    fn clear_progress(&self, id: PlaylistId) -> Result<(), StoreError> {
        lock(&self.inner).progress.remove(&id);
        Ok(())
    }

    fn flush(&self, _limit: Duration) -> bool {
        true
    }

    fn hidden_groups(&self, id: PlaylistId) -> Result<HashSet<String>, StoreError> {
        Ok(lock(&self.inner)
            .hidden
            .get(&id)
            .cloned()
            .unwrap_or_default())
    }

    fn set_group_hidden(
        &self,
        id: PlaylistId,
        group_norm: &str,
        hidden: bool,
    ) -> Result<(), StoreError> {
        let mut inner = lock(&self.inner);
        let set = inner.hidden.entry(id).or_default();
        if hidden {
            set.insert(group_norm.to_owned());
        } else {
            set.remove(group_norm);
        }
        Ok(())
    }

    fn settings(&self) -> Result<Settings, StoreError> {
        Ok(lock(&self.inner)
            .settings
            .clone()
            .unwrap_or_else(|| Settings::defaults(self.locale.as_deref())))
    }

    fn save_settings(&self, settings: &Settings) -> Result<(), StoreError> {
        lock(&self.inner).settings = Some(settings.clone());
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------

/// Scripted response of [`FakeFetcher`].
#[derive(Debug, Clone)]
pub enum FakeResponse {
    /// Body served in chunks of `chunk` bytes, waiting `delay` before each chunk.
    Body {
        bytes: Vec<u8>,
        chunk: usize,
        delay: Duration,
    },
    Error(FetchError),
}

impl FakeResponse {
    pub fn body(bytes: impl Into<Vec<u8>>) -> Self {
        Self::Body {
            bytes: bytes.into(),
            chunk: 4096,
            delay: Duration::ZERO,
        }
    }
}

/// [`Fetcher`] that serves scripted responses by exact URL and counts requests.
#[derive(Debug, Default)]
pub struct FakeFetcher {
    responses: Mutex<HashMap<String, FakeResponse>>,
    requests: Mutex<Vec<FetchRequest>>,
    calls: AtomicUsize,
}

impl FakeFetcher {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn respond(&self, url: &str, response: FakeResponse) {
        lock(&self.responses).insert(url.to_owned(), response);
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    pub fn requests(&self) -> Vec<FetchRequest> {
        lock(&self.requests).clone()
    }
}

impl Fetcher for FakeFetcher {
    fn open(
        &self,
        req: &FetchRequest,
        cancel: &CancelToken,
    ) -> Result<Box<dyn Read + Send>, FetchError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        lock(&self.requests).push(req.clone());
        if cancel.is_cancelled() {
            return Err(FetchError::Cancelled);
        }
        match lock(&self.responses).get(req.url.expose()).cloned() {
            Some(FakeResponse::Body {
                bytes,
                chunk,
                delay,
            }) => Ok(Box::new(ChunkedReader {
                bytes,
                pos: 0,
                chunk: chunk.max(1),
                delay,
                cancel: cancel.clone(),
            })),
            Some(FakeResponse::Error(err)) => Err(err),
            None => Err(FetchError::Unreachable),
        }
    }
}

struct ChunkedReader {
    bytes: Vec<u8>,
    pos: usize,
    chunk: usize,
    delay: Duration,
    cancel: CancelToken,
}

impl Read for ChunkedReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        if self.pos >= self.bytes.len() {
            return Ok(0);
        }
        if !self.delay.is_zero() {
            std::thread::sleep(self.delay);
        }
        let n = self.chunk.min(buf.len()).min(self.bytes.len() - self.pos);
        buf[..n].copy_from_slice(&self.bytes[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

// ---------------------------------------------------------------------------------------------

/// Manually advanced clock.
#[derive(Debug)]
pub struct FakeClock {
    start_wall: Timestamp,
    start_mono: Instant,
    elapsed: Mutex<Duration>,
}

impl FakeClock {
    pub fn new(start: Timestamp) -> Self {
        Self {
            start_wall: start,
            start_mono: Instant::now(),
            elapsed: Mutex::default(),
        }
    }

    pub fn advance(&self, by: Duration) {
        *lock(&self.elapsed) += by;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Timestamp {
        let elapsed = i64::try_from(lock(&self.elapsed).as_millis()).unwrap_or(i64::MAX);
        Timestamp(self.start_wall.0.saturating_add(elapsed))
    }

    fn monotonic(&self) -> Instant {
        self.start_mono + *lock(&self.elapsed)
    }
}

// ---------------------------------------------------------------------------------------------

/// In-memory [`SecretStore`] that reports the given backend.
#[derive(Debug)]
pub struct MemSecretStore {
    kind: SecretBackend,
    secrets: Mutex<HashMap<PlaylistId, SecretUrl>>,
    /// `put` fails with [`SecretError::Unavailable`] (a keystore that stopped answering).
    failing: bool,
}

impl MemSecretStore {
    pub fn new(kind: SecretBackend) -> Self {
        Self {
            kind,
            secrets: Mutex::default(),
            failing: false,
        }
    }

    /// A store that cannot save secrets.
    pub fn failing(kind: SecretBackend) -> Self {
        Self {
            failing: true,
            ..Self::new(kind)
        }
    }
}

impl SecretStore for MemSecretStore {
    fn kind(&self) -> SecretBackend {
        self.kind
    }

    fn put(&self, id: PlaylistId, url: &SecretUrl) -> Result<(), SecretError> {
        if self.failing {
            return Err(SecretError::Unavailable);
        }
        lock(&self.secrets).insert(id, url.clone());
        Ok(())
    }

    fn get(&self, id: PlaylistId) -> Result<Option<SecretUrl>, SecretError> {
        Ok(lock(&self.secrets).get(&id).cloned())
    }

    fn delete(&self, id: PlaylistId) -> Result<(), SecretError> {
        lock(&self.secrets).remove(&id);
        Ok(())
    }
}

/// In-memory [`LogoCache`].
#[derive(Debug, Default)]
pub struct MemLogoCache {
    entries: Mutex<HashMap<String, LogoLookup>>,
}

impl LogoCache for MemLogoCache {
    fn get(&self, logo_url: &str) -> LogoLookup {
        lock(&self.entries)
            .get(logo_url)
            .cloned()
            .unwrap_or(LogoLookup::Miss)
    }

    fn store(&self, logo_url: &str, _bytes: &[u8]) -> Result<PathBuf, StoreError> {
        let path = PathBuf::from(format!("mem-logo-{}", lock(&self.entries).len()));
        lock(&self.entries).insert(logo_url.to_owned(), LogoLookup::Hit(path.clone()));
        Ok(path)
    }

    fn mark_failed(&self, logo_url: &str) {
        lock(&self.entries).insert(logo_url.to_owned(), LogoLookup::RecentlyFailed);
    }
}

/// Fixed [`SystemLocale`].
#[derive(Debug, Clone)]
pub struct FixedLocale(pub Option<String>);

impl SystemLocale for FixedLocale {
    fn locale(&self) -> Option<String> {
        self.0.clone()
    }
}
