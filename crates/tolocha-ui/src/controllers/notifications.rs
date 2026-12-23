//! Non-blocking notices after loading a playlist (FR-003, FR-046).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use tolocha_core::model::LoadOutcome;

/// How long a toast stays on screen.
pub const TOAST_DURATION: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// "Se ignoraron N entradas no válidas" (toast).
    SkippedEntries(u32),
    /// The playlist could not be loaded and the cached version is shown (toast).
    RefreshFailed,
    /// A newer version was published (toast, once per version; specification 005).
    UpdateAvailable,
    /// Credentials went to the owner-only file: shown once, as a dialog that needs an answer.
    InsecureSecretStorage,
}

impl Notice {
    /// Whether the notice is a dialog rather than a toast.
    pub fn is_dialog(self) -> bool {
        matches!(self, Self::InsecureSecretStorage)
    }
}

/// Notices for a playlist that was just added or loaded.
pub fn after_load(outcome: &LoadOutcome, insecure_secret_warning: bool) -> Vec<Notice> {
    let mut notices = Vec::new();
    if let LoadOutcome::Ok { skipped, .. } = outcome
        && *skipped > 0
    {
        notices.push(Notice::SkippedEntries(*skipped));
    }
    if insecure_secret_warning {
        notices.push(Notice::InsecureSecretStorage);
    }
    notices
}

/// Toasts are shown one at a time, each for [`TOAST_DURATION`]; dialogs wait for `dismiss`.
#[derive(Debug, Default)]
pub struct Notifications {
    queue: VecDeque<Notice>,
    current: Option<(Notice, Instant)>,
}

impl Notifications {
    pub fn push(&mut self, notice: Notice, now: Instant) {
        self.queue.push_back(notice);
        self.poll(now);
    }

    pub fn extend(&mut self, notices: impl IntoIterator<Item = Notice>, now: Instant) {
        self.queue.extend(notices);
        self.poll(now);
    }

    /// Advances time; returns the notice to show.
    pub fn poll(&mut self, now: Instant) -> Option<Notice> {
        if let Some((notice, since)) = self.current
            && !notice.is_dialog()
            && now.duration_since(since) >= TOAST_DURATION
        {
            self.current = None;
        }
        if self.current.is_none() {
            self.current = self.queue.pop_front().map(|n| (n, now));
        }
        self.current.map(|(n, _)| n)
    }

    pub fn current(&self) -> Option<Notice> {
        self.current.map(|(n, _)| n)
    }

    /// Closes the current notice (dialog answered or toast dismissed).
    pub fn dismiss(&mut self, now: Instant) -> Option<Notice> {
        self.current = None;
        self.poll(now)
    }

    /// When the current toast expires, if any.
    pub fn deadline(&self) -> Option<Instant> {
        self.current
            .filter(|(n, _)| !n.is_dialog())
            .map(|(_, since)| since + TOAST_DURATION)
    }
}
