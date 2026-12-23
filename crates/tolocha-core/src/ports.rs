//! Ports: the infrastructure the core needs, implemented by `tolocha-store`, `tolocha-net` and
//! the platform layer (contracts/core-services.md). Test doubles live in [`crate::testing`].

use std::collections::HashSet;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::guide::matching::MatchKind;
use crate::guide::schedule::{NowNext, Slot};
use crate::guide::{GuideError, GuideOutcome, GuideSummary, Programme};
use crate::identity::ChannelKey;
use crate::model::{
    CertificateProblem, Favorite, GuideMode, HistoryEntry, LoadOutcome, PlaylistId, PlaylistName,
    RefreshPolicy, Settings, Timestamp,
};
use crate::progress::Progress;
use crate::redact::{RedactedUrl, SecretUrl};
use crate::snapshot::PlaylistSnapshot;
use crate::sync::clock::DeviceId;
use crate::sync::item::Item;
use crate::sync::merge::State;
use crate::tracks::TrackChoice;
use std::collections::BTreeSet;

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

/// An address as persisted: with credentials only the redacted form, and the full one in the
/// [`SecretStore`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredUrl {
    pub url: Option<SecretUrl>,
    pub redacted: RedactedUrl,
    pub has_secret: bool,
}

/// What a playlist row keeps about its guide (data-model.md `playlists.guide_*`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GuideInfo {
    pub mode: GuideMode,
    /// The one the user gave.
    pub custom: Option<StoredUrl>,
    /// The one of the header of the playlist.
    pub declared: Option<StoredUrl>,
    pub success_at: Option<Timestamp>,
    pub outcome: Option<GuideOutcome>,
    pub attempted_at: Option<Timestamp>,
    /// Failures in a row.
    pub attempts: u32,
}

impl GuideInfo {
    /// Whether to ask, once, about the guide the playlist declares (FR-001).
    pub fn should_offer(&self) -> bool {
        self.mode == GuideMode::Ask && self.declared.is_some()
    }

    /// The address that would be downloaded in this mode. `Ask` shows the declared one.
    pub fn address(&self) -> Option<&StoredUrl> {
        match self.mode {
            GuideMode::Ask | GuideMode::Auto => self.declared.as_ref(),
            GuideMode::Custom => self.custom.as_ref(),
            GuideMode::Off => None,
        }
    }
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
    pub guide: GuideInfo,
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
    pub guide_mode: GuideMode,
    pub guide_custom: Option<StoredUrl>,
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
    /// What the header of the playlist declares now.
    fn set_declared_guide(
        &self,
        id: PlaylistId,
        declared: Option<&StoredUrl>,
    ) -> Result<(), StoreError>;
    fn set_guide_mode(&self, id: PlaylistId, mode: GuideMode) -> Result<(), StoreError>;
    /// Stores `success_at`, `outcome`, `attempted_at` and `attempts` of `guide`.
    fn record_guide(&self, id: PlaylistId, guide: &GuideInfo) -> Result<(), StoreError>;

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

/// What a secret belongs to (data-model.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SecretId {
    /// The address of a playlist.
    Playlist(PlaylistId),
    /// The guide address the user gave.
    Guide(PlaylistId),
    /// The guide address the playlist declares.
    DeclaredGuide(PlaylistId),
    /// The keys of this device (specification 005, block B).
    Identity,
}

impl SecretId {
    /// The secrets that go away with a playlist.
    pub fn of_playlist(id: PlaylistId) -> [Self; 3] {
        [Self::Playlist(id), Self::Guide(id), Self::DeclaredGuide(id)]
    }

    /// The name it is stored under. That of a playlist address is its number, as it always
    /// was.
    pub fn name(self) -> String {
        match self {
            Self::Playlist(id) => id.0.to_string(),
            Self::Guide(id) => format!("{}-guide", id.0),
            Self::DeclaredGuide(id) => format!("{}-declared-guide", id.0),
            Self::Identity => "identity".to_owned(),
        }
    }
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
    fn put(&self, id: SecretId, url: &SecretUrl) -> Result<(), SecretError>;
    fn get(&self, id: SecretId) -> Result<Option<SecretUrl>, SecretError>;
    fn delete(&self, id: SecretId) -> Result<(), SecretError>;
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

// ---------------------------------------------------------------------------------------------
// Updates (specification 005, block C)
// ---------------------------------------------------------------------------------------------

/// What the platform does with a new version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallSupport {
    /// It only opens the page of the release.
    Link,
    /// It downloads the package and hands it to the system installer.
    Install,
}

/// What the system said about a package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallOutcome {
    /// The installer of the system is on screen.
    Opened,
    /// Damaged, or not what was announced.
    Invalid,
    /// Signed with another key: it cannot replace the installed app.
    OtherSignature,
    Rejected,
}

pub trait UpdateInstaller: Send + Sync {
    fn support(&self) -> InstallSupport;
    /// Whether the user allows this app to install packages.
    fn can_install(&self) -> bool;
    /// Shows the system setting that allows it.
    fn open_permission(&self);
    /// Free bytes where `path` would be written; `None` if it cannot be told.
    fn free_space(&self, path: &std::path::Path) -> Option<u64>;
    /// Checks the package and hands it over. Waits: not for the interface thread.
    fn install(&self, path: &std::path::Path, apk: &crate::release::Apk) -> InstallOutcome;
}

/// Opens an address outside the app.
pub trait Links: Send + Sync {
    /// Whether something took it.
    fn open(&self, url: &str) -> bool;
}

// ---------------------------------------------------------------------------------------------
// Guide (specification 005, block A)
// ---------------------------------------------------------------------------------------------

/// The guides stored on this device, one per playlist. Every call does disk work: not for the
/// interface thread.
pub trait GuideStore: Send + Sync {
    /// Reads a guide (plain or gzip), keeps the programmes of `channels` (`tvg-id`, name)
    /// around `now` and replaces the stored one. On failure the previous one stays.
    fn replace(
        &self,
        id: PlaylistId,
        channels: &[(Option<String>, String)],
        reader: Box<dyn Read + Send>,
        lang: &str,
        now: i64,
    ) -> Result<GuideSummary, GuideError>;
    /// Which guide channel each playlist channel stands for; empty without a guide.
    fn links(&self, id: PlaylistId) -> Result<Vec<(MatchKind, String, u32)>, GuideError>;
    /// Now and next of every guide channel at `at` (seconds since 1970).
    fn now_next(&self, id: PlaylistId, at: i64) -> Result<Vec<(u32, NowNext)>, GuideError>;
    /// The programmes of a guide channel that touch `[from, to)`, sorted, without their
    /// subtitle, description and category.
    fn day(
        &self,
        id: PlaylistId,
        channel: u32,
        from: i64,
        to: i64,
    ) -> Result<Vec<Programme>, GuideError>;
    /// Title and times of the programmes of several guide channels that touch `[from, to)`,
    /// in the order asked for.
    fn grid(
        &self,
        id: PlaylistId,
        channels: &[u32],
        from: i64,
        to: i64,
    ) -> Result<Vec<(u32, Vec<Slot>)>, GuideError>;
    /// One programme with everything the guide says of it.
    fn programme(
        &self,
        id: PlaylistId,
        channel: u32,
        start: i64,
    ) -> Result<Option<Programme>, GuideError>;
    fn remove(&self, id: PlaylistId) -> Result<(), GuideError>;
}

/// What a change received from elsewhere touched, so that only that is shown again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changed {
    /// Playlists added or with their settings changed.
    pub lists: BTreeSet<PlaylistId>,
    pub removed: BTreeSet<PlaylistId>,
    pub favorites: BTreeSet<PlaylistId>,
    pub hidden_groups: BTreeSet<PlaylistId>,
    /// History or saved positions.
    pub history: BTreeSet<PlaylistId>,
    pub tracks: BTreeSet<PlaylistId>,
    pub members: bool,
}

impl Changed {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The content of a received file list that is not here yet (R-68).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedFile {
    pub list: crate::sync::item::ListUid,
    /// BLAKE3, in hexadecimal.
    pub hash: String,
}

/// How far a companion device is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peer {
    pub device: DeviceId,
    /// The last change of this device it has confirmed.
    pub sent_seq: u64,
    pub last_contact: Option<Timestamp>,
    pub last_address: Option<String>,
}

/// The shared data as stamped items (specification 005, R-64 and R-65).
pub trait ChangeLog: Send + Sync {
    fn device(&self) -> Result<DeviceId, StoreError>;
    /// Everything, deletions included, with its values.
    fn state(&self) -> Result<State, StoreError>;
    /// The members of the group, removed ones included, without reading everything else.
    fn members(&self) -> Result<Vec<crate::sync::item::Item>, StoreError> {
        let mut items = self.state()?.into_items();
        items.retain(|i| i.kind == crate::sync::item::Kind::Member);
        Ok(items)
    }
    /// Up to `limit` changes after `after`, lists first, and the number of the last one.
    fn changes_since(&self, after: u64, limit: usize) -> Result<(Vec<Item>, u64), StoreError>;
    /// The number of the last change.
    fn last_seq(&self) -> Result<u64, StoreError>;
    /// Merges what arrived, all or nothing.
    fn apply(&self, items: Vec<Item>) -> Result<Changed, StoreError>;
    /// Stores the result of joining a group: what is not in `state` goes.
    fn replace(&self, state: State) -> Result<Changed, StoreError>;
    /// Received file lists whose content has to be asked for.
    fn missing_files(&self) -> Result<Vec<SharedFile>, StoreError>;
    /// A file here with that content, to send it.
    fn file_path(&self, hash: &str) -> Result<Option<std::path::PathBuf>, StoreError>;
    /// Keeps the content of a received list, if it is the one expected.
    fn store_file(
        &self,
        list: crate::sync::item::ListUid,
        content: &[u8],
    ) -> Result<Changed, StoreError>;
    fn peers(&self) -> Result<Vec<Peer>, StoreError>;
    fn save_peer(&self, peer: &Peer) -> Result<(), StoreError>;
    fn remove_peer(&self, device: DeviceId) -> Result<(), StoreError>;
}

/// Where a backup is written: all of it, or nothing is left.
pub trait BackupSink: std::io::Write + Send {
    /// Makes what was written the chosen file. Dropping without this discards it.
    fn commit(self: Box<Self>) -> std::io::Result<()>;
}
