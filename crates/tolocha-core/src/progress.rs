//! Where a film or an episode was left, and whether it was watched (specification 004;
//! data-model.md "Progreso").

use std::time::{Duration, Instant};

use crate::identity::ChannelKey;
use crate::video::Media;

/// Videos remembered per playlist; the least recent go first (FR-024).
pub const PROGRESS_LIMIT: usize = 2000;
/// Nothing is kept of a video played for less than this (FR-016).
const MIN_PLAYED: Duration = Duration::from_secs(30);
/// How often the position is saved while playing (FR-015).
const PERIOD: Duration = Duration::from_secs(10);
/// A longer advance between two samples is a jump, not playing. They come twice a second.
const MAX_ADVANCE_MS: i64 = 1500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressState {
    Partial,
    Watched,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub key: ChannelKey,
    /// 0 when watched.
    pub position_ms: i64,
    /// Unknown when marked as watched without ever opening it.
    pub duration_ms: Option<i64>,
    pub state: ProgressState,
}

impl Progress {
    /// What to show of a video left halfway, from 1 to 99.
    pub fn percent(&self) -> Option<u8> {
        if self.state == ProgressState::Watched {
            return None;
        }
        let duration = self.duration_ms.filter(|&d| d > 0)?;
        let percent = self.position_ms.saturating_mul(100) / duration;
        u8::try_from(percent.clamp(1, 99)).ok()
    }
}

/// A change to what is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgressUpdate {
    Save(Progress),
    Delete(ChannelKey),
}

/// Where opening a video must go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resume {
    FromStart,
    At(i64),
    /// What was saved is not of what was opened: it is forgotten and it starts from the start.
    Stale,
}

/// The point to ask the engine to start at, before knowing what will be opened.
pub fn start_point(saved: Option<&Progress>) -> Option<i64> {
    saved
        .filter(|p| p.state == ProgressState::Partial && p.position_ms > 0)
        .map(|p| p.position_ms)
}

/// Checks what was saved against what was opened.
pub fn resume_point(saved: Option<&Progress>, media: Media) -> Resume {
    let Some(saved) = saved else {
        return Resume::FromStart;
    };
    let Media::Video { duration_ms, .. } = media else {
        return Resume::Stale;
    };
    // More than 2 % apart: another file behind the same entry.
    if saved
        .duration_ms
        .is_some_and(|old| old.abs_diff(duration_ms).saturating_mul(50) > old.unsigned_abs())
    {
        return Resume::Stale;
    }
    start_point(Some(saved)).map_or(Resume::FromStart, Resume::At)
}

/// Decides what to save during one playback of one video.
#[derive(Debug, Clone)]
pub struct ProgressTracker {
    key: ChannelKey,
    duration_ms: i64,
    played: Duration,
    last_position_ms: Option<i64>,
    last_saved: Option<Instant>,
    /// Nothing is saved before this position: a better one is stored (rule 6).
    floor_ms: Option<i64>,
    stopped: bool,
    /// Already marked as watched: what plays in the last part does not add up again.
    marked: bool,
}

impl ProgressTracker {
    pub fn new(key: ChannelKey, duration_ms: i64) -> Self {
        Self {
            key,
            duration_ms,
            played: Duration::ZERO,
            last_position_ms: None,
            last_saved: None,
            floor_ms: None,
            stopped: false,
            marked: false,
        }
    }

    /// Where the video is, a couple of times a second while it plays.
    pub fn observe(&mut self, position_ms: i64, now: Instant) -> Option<ProgressUpdate> {
        let advance = position_ms - self.last_position_ms.replace(position_ms)?;
        if !(1..=MAX_ADVANCE_MS).contains(&advance) {
            return None;
        }
        self.played += Duration::from_millis(advance.unsigned_abs());
        let last_part = position_ms.saturating_mul(100) >= self.duration_ms.saturating_mul(95);
        if last_part && self.marked {
            // Halfway again only after playing as long again from earlier.
            self.played = Duration::ZERO;
            return None;
        }
        if !self.counts(position_ms) {
            return None;
        }
        if last_part {
            self.marked = true;
            self.played = Duration::ZERO;
            self.last_saved = None;
            return Some(self.update(0, ProgressState::Watched));
        }
        self.marked = false;
        if self
            .last_saved
            .is_some_and(|at| now.saturating_duration_since(at) < PERIOD)
        {
            return None;
        }
        self.last_saved = Some(now);
        Some(self.update(position_ms, ProgressState::Partial))
    }

    /// The position to save on pause, jump, change, exit, background and close.
    pub fn save(&mut self, position_ms: i64) -> Option<ProgressUpdate> {
        self.counts(position_ms)
            .then(|| self.update(position_ms, ProgressState::Partial))
    }

    /// The video reached its end.
    pub fn ended(&mut self) -> Option<ProgressUpdate> {
        let short = self.duration_ms < i64::try_from(MIN_PLAYED.as_millis()).unwrap_or(0);
        if self.stopped || (!short && self.played < MIN_PLAYED) {
            return None;
        }
        self.played = Duration::ZERO;
        Some(self.update(0, ProgressState::Watched))
    }

    /// Marked by hand or history cleared: nothing more in this playback (rule 5).
    pub fn stop(&mut self) {
        self.stopped = true;
    }

    /// The video could not start where it was left: that stays until passed (rule 6).
    pub fn keep_until(&mut self, position_ms: i64) {
        self.floor_ms = Some(position_ms);
    }

    fn counts(&mut self, position_ms: i64) -> bool {
        if self.floor_ms.is_some_and(|floor| position_ms >= floor) {
            self.floor_ms = None;
        }
        !self.stopped && self.floor_ms.is_none() && self.played >= MIN_PLAYED
    }

    fn update(&self, position_ms: i64, state: ProgressState) -> ProgressUpdate {
        ProgressUpdate::Save(Progress {
            key: self.key.clone(),
            position_ms,
            duration_ms: Some(self.duration_ms),
            state,
        })
    }
}
