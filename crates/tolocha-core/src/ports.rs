//! Ports: the infrastructure the core needs, implemented by `tolocha-store`, `tolocha-net` and
//! the platform layer (contracts/core-services.md). Test doubles live in [`crate::testing`].

use std::collections::HashSet;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::identity::ChannelKey;
use crate::model::{
    CertificateProblem, Favorite, HistoryEntry, LoadOutcome, PlaylistId, PlaylistName,
    RefreshPolicy, Settings, Timestamp,
};
use crate::progress::Progress;
use crate::redact::{RedactedUrl, SecretUrl};
use crate::snapshot::PlaylistSnapshot;
use crate::tracks::TrackChoice;

/// Cooperative cancellation shared between the requester and a worker.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

// ---------------------------------------------------------------------------------------------
// Network
// ---------------------------------------------------------------------------------------------

/// A download request. Headers are already resolved (channel > playlist > app default).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchRequest {
    pub url: SecretUrl,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
}

/// Download failure. `Display` never contains the URL.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FetchError {
    #[error("could not connect")]
    Unreachable,
    #[error("timed out")]
    Timeout,
    #[error("HTTP status {0}")]
    HttpStatus(u16),
    #[error("the certificate of the server is not valid ({0:?})")]
    Certificate(CertificateProblem),
    #[error("read error")]
    Io,
    #[error("cancelled")]
    Cancelled,
}

/// Streaming download of playlists and logos (implemented in `tolocha-net`).
pub trait Fetcher: Send + Sync {
    fn open(
        &self,
        req: &FetchRequest,
        cancel: &CancelToken,
    ) -> Result<Box<dyn Read + Send>, FetchError>;
}

// ---------------------------------------------------------------------------------------------
// Storage
// ---------------------------------------------------------------------------------------------

/// Persistence failure. `Display` never contains URLs.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    #[error("storage I/O error: {0}")]
    Io(String),
    #[error("stored data is corrupt or from an unknown version")]
    Corrupt,
    #[error("playlist not found")]
    NotFound,
    #[error("a playlist with that name already exists")]
    DuplicateName,
}

/// A playlist source as persisted. URLs with credentials are stored only in redacted form;
/// the full URL is in the [`SecretStore`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredSource {
    Url {
        url: Option<SecretUrl>,
        redacted: RedactedUrl,
        has_secret: bool,
    },
    File {
        path: PathBuf,
    },
    ImportedFile {
        original_name: String,
        stored: PathBuf,
    },
}

/// A playlist row as persisted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPlaylist {
    pub id: PlaylistId,
    pub name: PlaylistName,
    pub source: StoredSource,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
    pub refresh: RefreshPolicy,
    pub last_success_at: Option<Timestamp>,
    pub last_attempt: Option<LoadOutcome>,
    pub last_used_at: Timestamp,
    pub content_hash: Option<[u8; 32]>,
}

/// Fields a user creates or edits. `id: None` inserts a new playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistDraft {
    pub id: Option<PlaylistId>,
    pub name: PlaylistName,
    pub source: StoredSource,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
    pub refresh: RefreshPolicy,
    pub last_used_at: Timestamp,
}

/// Persistence of playlists, favorites, history, hidden groups, settings and snapshots.
pub trait Store: Send + Sync {
    fn playlists(&self) -> Result<Vec<StoredPlaylist>, StoreError>;
    /// Inserts or updates a playlist; the store assigns ids. Names are unique case-insensitively.
    fn upsert_playlist(&self, draft: &PlaylistDraft) -> Result<PlaylistId, StoreError>;
    /// Deletes the playlist and, in cascade, its favorites, history, hidden groups and snapshot.
    fn delete_playlist(&self, id: PlaylistId) -> Result<(), StoreError>;
    fn record_load(
        &self,
        id: PlaylistId,
        outcome: &LoadOutcome,
        success_at: Option<Timestamp>,
        content_hash: Option<[u8; 32]>,
    ) -> Result<(), StoreError>;
    fn touch_used(&self, id: PlaylistId, at: Timestamp) -> Result<(), StoreError>;

    fn load_snapshot(&self, id: PlaylistId) -> Result<Option<PlaylistSnapshot>, StoreError>;
    /// Writes atomically: a crash never leaves a half-written snapshot.
    fn save_snapshot(&self, id: PlaylistId, snapshot: &PlaylistSnapshot) -> Result<(), StoreError>;

    fn favorites(&self, id: PlaylistId) -> Result<Vec<Favorite>, StoreError>;
    fn set_favorites(&self, id: PlaylistId, favorites: &[Favorite]) -> Result<(), StoreError>;
    fn record_play(
        &self,
        id: PlaylistId,
        key: &ChannelKey,
        name: &str,
        at: Timestamp,
    ) -> Result<(), StoreError>;
    fn history(&self, id: PlaylistId) -> Result<Vec<HistoryEntry>, StoreError>;
    fn clear_history(&self, id: PlaylistId) -> Result<(), StoreError>;

    /// Where the films and episodes of a playlist were left. Waits for the database: not for
    /// the interface thread.
    fn progress(&self, id: PlaylistId) -> Result<Vec<Progress>, StoreError>;
    /// Stores it durably without waiting, keeping [`PROGRESS_LIMIT`](crate::progress::PROGRESS_LIMIT)
    /// per playlist. The writes of progress are applied in the order asked.
    fn save_progress(&self, id: PlaylistId, progress: &Progress) -> Result<(), StoreError>;
    /// Forgets one video, without waiting.
    fn delete_progress(&self, id: PlaylistId, key: &ChannelKey) -> Result<(), StoreError>;
    /// Forgets every video of the playlist, without waiting.
    fn clear_progress(&self, id: PlaylistId) -> Result<(), StoreError>;
    /// Waits for the writes already asked, `limit` at most; `false` if they are not done.
    fn flush(&self, limit: std::time::Duration) -> bool;
    fn hidden_groups(&self, id: PlaylistId) -> Result<HashSet<String>, StoreError>;
    fn set_group_hidden(
        &self,
        id: PlaylistId,
        group_norm: &str,
        hidden: bool,
    ) -> Result<(), StoreError>;

    /// The tracks chosen for a channel; the default when nothing was.
    fn track_choice(&self, id: PlaylistId, key: &ChannelKey) -> Result<TrackChoice, StoreError>;
    fn set_track_choice(
        &self,
        id: PlaylistId,
        key: &ChannelKey,
        choice: &TrackChoice,
    ) -> Result<(), StoreError>;

    fn settings(&self) -> Result<Settings, StoreError>;
    fn save_settings(&self, settings: &Settings) -> Result<(), StoreError>;
}

// ---------------------------------------------------------------------------------------------
// Secrets
// ---------------------------------------------------------------------------------------------

/// Where secrets end up (FR-046).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretBackend {
    /// The system keyring.
    System,
    /// Fallback file readable only by the owner; the user is warned once.
    OwnerOnlyFile,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    #[error("the secret store is unavailable")]
    Unavailable,
    #[error("secret store I/O error: {0}")]
    Io(String),
}

pub trait SecretStore: Send + Sync {
    fn kind(&self) -> SecretBackend;
    fn put(&self, id: PlaylistId, url: &SecretUrl) -> Result<(), SecretError>;
    fn get(&self, id: PlaylistId) -> Result<Option<SecretUrl>, SecretError>;
    fn delete(&self, id: PlaylistId) -> Result<(), SecretError>;
}

// ---------------------------------------------------------------------------------------------
// Logos, clock, locale
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogoLookup {
    Hit(PathBuf),
    Miss,
    /// Failed less than 24 h ago: do not retry yet.
    RecentlyFailed,
}

pub trait LogoCache: Send + Sync {
    fn get(&self, logo_url: &str) -> LogoLookup;
    fn store(&self, logo_url: &str, bytes: &[u8]) -> Result<PathBuf, StoreError>;
    fn mark_failed(&self, logo_url: &str);
}

pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;
    fn monotonic(&self) -> Instant;
}

/// The system locale, e.g. `es-ES` (research.md R-21).
pub trait SystemLocale: Send + Sync {
    fn locale(&self) -> Option<String>;
}
