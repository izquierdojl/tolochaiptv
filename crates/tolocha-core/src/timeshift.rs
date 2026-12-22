//! How far behind live the channel being watched is, and how far it may jump within what the
//! engine keeps in memory (specification 003; research.md R-31).
//!
//! The end of the buffer is not "live": there are always some seconds ahead that protect against
//! cuts. So the delay is counted, and going forward never eats into that margin.

use std::time::{Duration, Instant};

/// One press of left or right (FR-010).
pub const STEP: Duration = Duration::from_secs(5);
/// What is kept at most (FR-009).
pub const MAX_BEHIND: Duration = Duration::from_secs(60);
/// Shorter jumps are not worth sending: the limit is reached.
const MIN_JUMP: Duration = Duration::from_millis(500);

/// What the engine can jump to in memory, on the time line of the stream. With a full buffer
/// `start_ms` may be ahead of `position_ms`: what was seen is gone and jumps land on key frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub start_ms: i64,
    pub position_ms: i64,
    pub end_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Timeshift {
    behind: Duration,
    paused_at: Option<Instant>,
    window: Option<Window>,
}

impl Timeshift {
    pub fn behind(&self) -> Duration {
        self.behind
    }

    /// There is enough delay for a jump towards live.
    pub fn can_catch_up(&self) -> bool {
        self.behind >= MIN_JUMP
    }

    pub fn paused(&self) -> bool {
        self.paused_at.is_some()
    }

    pub fn set_window(&mut self, window: Window) {
        self.window = Some(window);
    }

    /// The jump to send to go back, in milliseconds (negative); `None` at the limit.
    pub fn rewind(&mut self) -> Option<i64> {
        let window = self.window?;
        let jump = STEP
            .min(span(window.start_ms, window.position_ms))
            .min(MAX_BEHIND.saturating_sub(self.behind));
        if jump < MIN_JUMP {
            return None;
        }
        self.behind += jump;
        Some(self.moved(-millis(jump)))
    }

    /// The jump to send to go towards live, in milliseconds; `None` when already there.
    pub fn forward(&mut self) -> Option<i64> {
        let window = self.window?;
        // The start may be ahead of the position, at the next key frame: the engine ignores a jump
        // to before it.
        let nearest = span(window.position_ms, window.start_ms);
        let jump = STEP
            .max(nearest)
            .min(span(window.position_ms, window.end_ms))
            .min(self.behind);
        if jump < MIN_JUMP || jump < nearest {
            return None;
        }
        self.behind -= jump;
        Some(self.moved(millis(jump)))
    }

    /// A jump that [`Timeshift::rewind`] or [`Timeshift::forward`] gave was not made.
    pub fn undo(&mut self, jump_ms: i64) {
        let jump = Duration::from_millis(jump_ms.unsigned_abs());
        self.behind = if jump_ms > 0 {
            self.behind + jump
        } else {
            self.behind.saturating_sub(jump)
        };
        self.moved(-jump_ms);
    }

    pub fn pause(&mut self, now: Instant) {
        self.paused_at.get_or_insert(now);
    }

    pub fn resume(&mut self, now: Instant) {
        if let Some(at) = self.paused_at.take() {
            self.behind += now.saturating_duration_since(at);
        }
    }

    /// Live again, with nothing buffered: another channel, a reconnection or another audio.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Keeps the position right until the engine reports the next one.
    fn moved(&mut self, jump_ms: i64) -> i64 {
        if let Some(window) = &mut self.window {
            window.position_ms += jump_ms;
        }
        jump_ms
    }
}

fn span(from_ms: i64, to_ms: i64) -> Duration {
    Duration::from_millis(u64::try_from(to_ms.saturating_sub(from_ms)).unwrap_or(0))
}

fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}
