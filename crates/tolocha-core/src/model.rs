//! Domain types (data-model.md). Field names follow the data model; constraints are enforced by
//! constructors where they apply to a single value.

use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::identity::ChannelKey;
use crate::redact::SecretUrl;

/// Milliseconds since the Unix epoch (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Timestamp(pub i64);

impl Timestamp {
    pub const fn from_millis(millis: i64) -> Self {
        Self(millis)
    }

    pub const fn as_millis(self) -> i64 {
        self.0
    }
}

/// Playlist identifier, assigned by the store and immutable (data-model.md Playlist.id).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlaylistId(pub i64);

/// Maximum length of a playlist name, in characters (data-model.md Playlist.name).
pub const PLAYLIST_NAME_MAX_CHARS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PlaylistNameError {
    #[error("the playlist name is empty")]
    Empty,
    #[error("the playlist name is longer than {PLAYLIST_NAME_MAX_CHARS} characters")]
    TooLong,
}

/// A validated playlist name: trimmed, 1–80 characters. Uniqueness across playlists
/// (case-insensitive) is enforced by `Library` using [`PlaylistName::uniqueness_key`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PlaylistName(String);

impl PlaylistName {
    pub fn new(raw: impl AsRef<str>) -> Result<Self, PlaylistNameError> {
        let trimmed = raw.as_ref().trim();
        if trimmed.is_empty() {
            return Err(PlaylistNameError::Empty);
        }
        if trimmed.chars().count() > PLAYLIST_NAME_MAX_CHARS {
            return Err(PlaylistNameError::TooLong);
        }
        Ok(Self(trimmed.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Key used to compare names without distinguishing case.
    pub fn uniqueness_key(&self) -> String {
        self.0.to_lowercase()
    }
}

impl TryFrom<String> for PlaylistName {
    type Error = PlaylistNameError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<PlaylistName> for String {
    fn from(name: PlaylistName) -> Self {
        name.0
    }
}

impl fmt::Display for PlaylistName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Where a playlist comes from (data-model.md Playlist.source; research.md R-18).
#[derive(Clone, PartialEq, Eq)]
pub enum PlaylistSource {
    /// Remote list. The full URL lives here in memory; it is persisted in the secret store when
    /// it carries credentials and in the playlists table otherwise.
    Url { url: SecretUrl },
    /// Desktop: a reference to a local file, read again on every refresh.
    File { path: PathBuf },
    /// Android: a private copy of a document picked with the system file picker.
    ImportedFile {
        original_name: String,
        stored: PathBuf,
    },
}

impl PlaylistSource {
    pub fn from_url(url: SecretUrl) -> Self {
        Self::Url { url }
    }

    /// Whether the source holds credentials that must go to the secret store (FR-046).
    pub fn has_secret(&self) -> bool {
        matches!(self, Self::Url { url } if url.has_credentials())
    }

    pub fn is_local(&self) -> bool {
        !matches!(self, Self::Url { .. })
    }
}

impl fmt::Display for PlaylistSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Url { url } => write!(f, "{}", url.redacted()),
            Self::File { path } => f.write_str(&file_name(path)),
            Self::ImportedFile { original_name, .. } => f.write_str(original_name),
        }
    }
}

impl fmt::Debug for PlaylistSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Url { url } => write!(f, "Url({:?})", url.redacted()),
            Self::File { path } => write!(f, "File({})", path.display()),
            Self::ImportedFile {
                original_name,
                stored,
            } => {
                write!(f, "ImportedFile({original_name}, {})", stored.display())
            }
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Automatic refresh policy (data-model.md Playlist.refresh; FR-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RefreshPolicy {
    OnStartup,
    Daily,
    Never,
}

impl RefreshPolicy {
    /// `OnStartup` for URLs, `Never` for local and imported files.
    pub fn default_for(source: &PlaylistSource) -> Self {
        if source.is_local() {
            Self::Never
        } else {
            Self::OnStartup
        }
    }
}

/// Where the guide of a playlist comes from (data-model.md `playlists.guide_mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GuideMode {
    /// Not decided: the playlist is older than the guide, and the user has not been asked.
    #[default]
    Ask,
    /// The one the playlist declares.
    Auto,
    /// The one the user gave.
    Custom,
    Off,
}

/// What is wrong with the certificate of an HTTPS server (FR-010). The app never offers to go on
/// anyway: a certificate that the system does not recognise is always refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CertificateProblem {
    /// It expired, or it is not valid yet.
    Expired,
    /// Not issued by an authority the system trusts: also what a self-signed one looks like.
    UnknownIssuer,
    /// It was issued for another server name.
    NameMismatch,
    /// Any other reason to reject it.
    Other,
}

/// Why loading a playlist failed. A failure never replaces the previous valid content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub enum LoadError {
    #[error("the source is unreachable")]
    Unreachable,
    #[error("the source did not answer in time")]
    Timeout,
    #[error("the server answered with HTTP status {0}")]
    HttpStatus(u16),
    #[error("the certificate of the server is not valid ({0:?})")]
    Certificate(CertificateProblem),
    /// Not an M3U playlist. `looks_like_stream` is set for HLS master playlists.
    #[error("the content is not an M3U playlist")]
    NotM3u { looks_like_stream: bool },
    #[error("the playlist contains no channels")]
    Empty,
    #[error("the file could not be read")]
    Io,
    #[error("loading was cancelled")]
    Cancelled,
}

/// Result of the last load attempt (data-model.md Playlist.last_attempt).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoadOutcome {
    Ok {
        channels: u32,
        skipped: u32,
        duplicates: u32,
    },
    Failed {
        reason: LoadError,
        at: Timestamp,
    },
}

/// A playlist as known to the library (data-model.md Playlist).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist {
    pub id: PlaylistId,
    pub name: PlaylistName,
    pub source: PlaylistSource,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
    pub refresh: RefreshPolicy,
    pub last_success_at: Option<Timestamp>,
    pub last_attempt: Option<LoadOutcome>,
    pub last_used_at: Timestamp,
    pub content_hash: Option<[u8; 32]>,
}

/// Stream protocol, deduced from scheme and extension (FR-022a).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StreamProtocol {
    Http,
    Hls,
    MpegTs,
    /// Not playable in the MVP; holds the lower-case scheme (`rtmp`, `udp`…).
    Unsupported(String),
}

impl StreamProtocol {
    pub fn is_supported(&self) -> bool {
        !matches!(self, Self::Unsupported(_))
    }
}

/// A group of a playlist (data-model.md Group). An empty `name` is the "ungrouped" group; the UI
/// shows its translated label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    pub position: u32,
    pub channel_range: Range<u32>,
}

impl Group {
    pub fn is_ungrouped(&self) -> bool {
        self.name.is_empty()
    }
}

/// Reference to a group for presentation, including the special groups (FR-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupRef {
    Favorites,
    Recent,
    /// Index into `PlaylistSnapshot::groups`.
    Named(u32),
    Ungrouped,
}

/// A playable entry of a playlist (data-model.md Channel).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    pub index: u32,
    pub name: String,
    pub url: SecretUrl,
    pub group: u32,
    pub logo: Option<String>,
    pub tvg_id: Option<String>,
    pub number: u32,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
    pub protocol: StreamProtocol,
    pub key: ChannelKey,
    pub search_key: String,
}

/// Availability of a favorite against the current snapshot (data-model.md Favorite.state).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FavoriteState {
    Available(u32),
    NotAvailable,
}

/// A favorite channel (data-model.md Favorite).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Favorite {
    pub playlist_id: PlaylistId,
    pub key: ChannelKey,
    pub position: u32,
    pub last_known_name: String,
}

/// A watched channel (data-model.md HistoryEntry).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub playlist_id: PlaylistId,
    pub key: ChannelKey,
    pub played_at: Timestamp,
    pub last_known_name: String,
}

/// Interface language (FR-036).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    Es,
    En,
}

impl Language {
    /// `Es` for Spanish locales, `En` for anything else (research.md R-21).
    pub fn from_locale(locale: Option<&str>) -> Self {
        let lang = locale
            .unwrap_or_default()
            .split(['-', '_', '.'])
            .next()
            .unwrap_or_default();
        if lang.eq_ignore_ascii_case("es") {
            Self::Es
        } else {
            Self::En
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
        }
    }
}

/// What to do on startup (FR-037).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum StartupChannel {
    #[default]
    None,
    LastWatched,
}

/// Global settings (data-model.md Settings).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub language: Language,
    pub startup_channel: StartupChannel,
    pub active_playlist: Option<PlaylistId>,
    pub insecure_secret_warning_shown: bool,
    /// Ask for new versions when the app starts, once a day (specification 005). Off until the
    /// user turns it on.
    pub update_check: bool,
    pub update_checked_at: Option<Timestamp>,
    /// The newest version already announced, so that it is announced once.
    pub update_notified_version: Option<crate::release::Version>,
    /// What other devices call this one; `None` until the user changes it (specification 005).
    pub device_name: Option<String>,
    /// Share data with the devices of the group. Off until the user turns it on.
    pub sharing: bool,
}

impl Settings {
    /// Defaults for a fresh profile, given the system locale.
    pub fn defaults(system_locale: Option<&str>) -> Self {
        Self {
            language: Language::from_locale(system_locale),
            startup_channel: StartupChannel::None,
            active_playlist: None,
            insecure_secret_warning_shown: false,
            update_check: false,
            update_checked_at: None,
            device_name: None,
            sharing: false,
            update_notified_version: None,
        }
    }
}
