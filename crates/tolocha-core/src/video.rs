//! Films and episodes: files with a beginning and an end (specification 004).

use std::time::{Duration, Instant};

use crate::redact::SecretUrl;
use crate::timeshift::Window;

/// One press of left or right, and the buttons (FR-008).
pub const STEP: Duration = Duration::from_secs(10);
/// A pending jump is made after this long without presses (FR-007).
pub const QUIET: Duration = Duration::from_millis(500);
/// No jump goes closer to the end: beyond it the file would end at once (research.md R-44).
pub const END_GUARD: Duration = Duration::from_secs(1);
/// Data that ends this close to the duration is the end of the video (research.md R-46).
pub const END_MARGIN: Duration = Duration::from_secs(5);

/// What was found on opening an entry (research.md R-43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Media {
    Live,
    Video { duration_ms: i64, seekable: bool },
}

const EXTENSIONS: &[&str] = &[
    "mkv", "avi", "mp4", "m4v", "mov", "wmv", "flv", "webm", "mpg", "mpeg", "vob", "ogv", "divx",
    "3gp",
];

/// Whether an address points to a video file, without connecting (FR-030). `ts` and `m3u8` do
/// not count: they are what live channels use.
pub fn looks_like_video(url: &SecretUrl) -> bool {
    let Some((_, rest)) = url.expose().split_once("://") else {
        return false;
    };
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let Some((_, path)) = rest.split_once('/') else {
        return false;
    };
    if path.starts_with("movie/") || path.starts_with("series/") {
        return true;
    }
    let file = path.rsplit('/').next().unwrap_or_default();
    file.rsplit_once('.')
        .is_some_and(|(_, ext)| EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

/// Seconds of video per second held, by the time the arrow has been held (research.md R-49).
const SPEEDS: [(Duration, i64); 3] = [
    (Duration::from_secs(2), 60),
    (Duration::from_secs(5), 240),
    (Duration::MAX, 600),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Back,
    Forward,
}

/// Presses of one arrow that add up to one jump.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Gesture {
    direction: Direction,
    since: Instant,
    last: Instant,
    /// Where it is going; the published position may lag behind.
    aim_ms: i64,
    held: bool,
}

/// Where a video is and where it is going (data-model.md "Posición"). It replaces the
/// timeshift of live channels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transport {
    duration_ms: i64,
    seekable: bool,
    position_ms: i64,
    loaded: (i64, i64),
    target_ms: Option<i64>,
    /// The target has not been sent yet.
    pending: bool,
    gesture: Option<Gesture>,
}

fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

impl Transport {
    pub fn new(duration_ms: i64, seekable: bool) -> Self {
        Self {
            duration_ms,
            seekable,
            position_ms: 0,
            loaded: (0, 0),
            target_ms: None,
            pending: false,
            gesture: None,
        }
    }

    pub fn duration_ms(&self) -> i64 {
        self.duration_ms
    }

    pub fn seekable(&self) -> bool {
        self.seekable
    }

    /// The position to show: where it is going while a jump is on its way.
    pub fn shown_ms(&self) -> i64 {
        self.target_ms.unwrap_or(self.position_ms)
    }

    /// What is loaded around the position, for the bar.
    pub fn loaded(&self) -> (i64, i64) {
        self.loaded
    }

    /// There is a jump not yet sent.
    pub fn pending(&self) -> bool {
        self.pending
    }

    /// What the engine published.
    pub fn set_window(&mut self, window: Window) {
        self.position_ms = window.position_ms;
        self.loaded = (window.start_ms, window.end_ms);
        if !self.pending {
            self.target_ms = None;
        }
    }

    fn clamped(&self, ms: i64) -> i64 {
        ms.clamp(0, (self.duration_ms - millis(END_GUARD)).max(0))
    }

    /// One press of an arrow or of a jump button; `repeat` when the key is being held, and
    /// `on_bar` when the bar has the focus. Returns the jump to make now, if any: only the first
    /// press outside the bar makes one.
    pub fn step(
        &mut self,
        direction: Direction,
        repeat: bool,
        on_bar: bool,
        now: Instant,
    ) -> Option<i64> {
        let going = self.gesture.filter(|g| {
            g.direction == direction && (repeat || now.saturating_duration_since(g.last) < QUIET)
        });
        let base = going.map_or_else(|| self.shown_ms(), |g| g.aim_ms);
        let (since, distance) = match going {
            Some(g) if repeat => {
                let held = now.saturating_duration_since(g.since);
                let speed = SPEEDS
                    .iter()
                    .find(|(until, _)| held <= *until)
                    .map_or(0, |(_, speed)| *speed);
                let passed = now.saturating_duration_since(g.last).min(QUIET);
                (g.since, millis(passed).saturating_mul(speed))
            }
            Some(g) => (g.since, millis(STEP)),
            None => (now, millis(STEP)),
        };
        let signed = match direction {
            Direction::Back => -distance,
            Direction::Forward => distance,
        };
        let aim = self.clamped(base.saturating_add(signed));
        let moved = aim != base;
        self.gesture = Some(Gesture {
            direction,
            since,
            last: now,
            aim_ms: aim,
            held: repeat || going.is_some_and(|g| g.held),
        });
        if !moved {
            return None;
        }
        self.target_ms = Some(aim);
        self.pending = on_bar || going.is_some() || repeat;
        (!self.pending).then_some(aim)
    }

    /// The arrow was let go: a held one jumps now, and outside the bar any pending one does.
    pub fn release(&mut self, on_bar: bool) -> Option<i64> {
        if on_bar && !self.gesture.is_some_and(|g| g.held) {
            return None;
        }
        self.commit()
    }

    /// Makes the pending jump (Enter or OK on the bar).
    pub fn commit(&mut self) -> Option<i64> {
        if !std::mem::take(&mut self.pending) {
            return None;
        }
        self.target_ms
    }

    /// Forgets the pending jump; `false` when there was none.
    pub fn cancel(&mut self) -> bool {
        if !std::mem::take(&mut self.pending) {
            return false;
        }
        self.target_ms = None;
        self.gesture = None;
        true
    }

    /// Jumps to a point chosen with a pointer.
    pub fn seek_to(&mut self, ms: i64) -> Option<i64> {
        let target = self.clamped(ms);
        self.gesture = None;
        self.pending = false;
        self.target_ms = Some(target);
        Some(target)
    }

    /// The engine could not make the last jump.
    pub fn refused(&mut self) {
        self.target_ms = None;
        self.pending = false;
        self.gesture = None;
    }

    /// When [`Transport::tick`] must run next.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.gesture
            .filter(|_| self.pending)
            .map(|g| g.last + QUIET)
    }

    /// The pending jump, once the presses have stopped.
    pub fn tick(&mut self, now: Instant) -> Option<i64> {
        if self.next_deadline().is_some_and(|at| now >= at) {
            self.commit()
        } else {
            None
        }
    }
}
