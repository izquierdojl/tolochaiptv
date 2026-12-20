//! When to refresh each playlist in the background (FR-007, FR-008).
//!
//! The scheduler only decides; the app runs `Library::load` on a worker and publishes the new
//! snapshot at once (an `Arc` swap), reconciling favorites and history against it. A failed
//! refresh keeps the previous snapshot (`Library::load` records the attempt).

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use crate::model::{LoadError, LoadOutcome, PlaylistId, RefreshPolicy, Timestamp};
use crate::ports::{Clock, StoredPlaylist};

/// `Daily` playlists are refreshed when their last success is older than this.
pub const DAILY: Duration = Duration::from_secs(24 * 3600);
/// After a failed attempt, wait this long before trying again.
pub const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(3600);
/// How often the app asks the scheduler.
pub const CHECK_EVERY: Duration = Duration::from_secs(15 * 60);

pub struct RefreshScheduler {
    clock: Arc<dyn Clock>,
    /// `OnStartup` playlists already refreshed (or tried) in this session.
    started: HashSet<PlaylistId>,
}

impl std::fmt::Debug for RefreshScheduler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RefreshScheduler")
            .field("started", &self.started)
            .finish_non_exhaustive()
    }
}

impl RefreshScheduler {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            started: HashSet::new(),
        }
    }

    /// Playlists to refresh now. `OnStartup` playlists are returned once per session.
    pub fn due(&mut self, playlists: &[StoredPlaylist]) -> Vec<PlaylistId> {
        let now = self.clock.now();
        playlists
            .iter()
            .filter(|p| match p.refresh {
                RefreshPolicy::Never => false,
                RefreshPolicy::OnStartup => self.started.insert(p.id),
                RefreshPolicy::Daily => {
                    let stale = p
                        .last_success_at
                        .is_none_or(|at| elapsed(at, now) >= DAILY);
                    let waiting = matches!(
                        &p.last_attempt,
                        Some(LoadOutcome::Failed { at, .. }) if elapsed(*at, now) < RETRY_AFTER_FAILURE
                    );
                    stale && !waiting
                }
            })
            .map(|p| p.id)
            .collect()
    }

    /// When to call [`Self::due`] again.
    pub fn next_check(&self) -> Duration {
        CHECK_EVERY
    }
}

/// Whether a failed background refresh is worth a notice: being offline is not (the refresh is
/// simply postponed), a broken source is.
pub fn announce_failure(err: &LoadError) -> bool {
    !matches!(
        err,
        LoadError::Unreachable | LoadError::Timeout | LoadError::Cancelled
    )
}

fn elapsed(since: Timestamp, now: Timestamp) -> Duration {
    Duration::from_millis(u64::try_from(now.0.saturating_sub(since.0)).unwrap_or(0))
}
