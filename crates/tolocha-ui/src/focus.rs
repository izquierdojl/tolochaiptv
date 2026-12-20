//! Spatial focus, digit entry and zapping throttle (contracts/input-actions.md "Reglas").

use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

use crate::input::Direction;

/// Logical-pixel rectangle of a focusable element.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    fn center(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

/// Picks the nearest candidate in `dir` from `from` (Up/Down/Left/Right only).
///
/// Candidates must lie beyond `from` in that direction. The score favours a short gap along
/// the direction and, twice as much, little offset across it, so moving right from a list row
/// lands on the row at the same height in the next column.
pub fn nearest<Id: Copy>(from: Rect, dir: Direction, candidates: &[(Id, Rect)]) -> Option<Id> {
    let (fx, fy) = from.center();
    let score = |r: &Rect| -> Option<f32> {
        let (cx, cy) = r.center();
        let (gap, across) = match dir {
            Direction::Right if r.x >= from.x + from.width - 0.5 => {
                (r.x - (from.x + from.width), cy - fy)
            }
            Direction::Left if r.x + r.width <= from.x + 0.5 => (from.x - (r.x + r.width), cy - fy),
            Direction::Down if r.y >= from.y + from.height - 0.5 => {
                (r.y - (from.y + from.height), cx - fx)
            }
            Direction::Up if r.y + r.height <= from.y + 0.5 => (from.y - (r.y + r.height), cx - fx),
            _ => return None,
        };
        Some(gap.max(0.0) + 2.0 * across.abs())
    };
    candidates
        .iter()
        .filter_map(|(id, r)| score(r).map(|s| (*id, s)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// Remembers the focused element of each view so it is restored when coming back (FR-018).
#[derive(Debug)]
pub struct FocusMemory<View, Id> {
    saved: HashMap<View, Id>,
}

impl<View: Eq + Hash, Id: Copy> Default for FocusMemory<View, Id> {
    fn default() -> Self {
        Self {
            saved: HashMap::new(),
        }
    }
}

impl<View: Eq + Hash, Id: Copy> FocusMemory<View, Id> {
    pub fn remember(&mut self, view: View, id: Id) {
        self.saved.insert(view, id);
    }

    pub fn restore(&self, view: &View) -> Option<Id> {
        self.saved.get(view).copied()
    }

    pub fn forget(&mut self, view: &View) {
        self.saved.remove(view);
    }
}

/// Channel-number entry: up to 5 digits, committed by `Activate` or after 1.5 s of silence.
#[derive(Debug, Default)]
pub struct DigitBuffer {
    digits: String,
    last: Option<Instant>,
}

impl DigitBuffer {
    pub const MAX_DIGITS: usize = 5;
    pub const COMMIT_AFTER: Duration = Duration::from_millis(1500);

    /// Adds a digit; a sixth digit is ignored.
    pub fn push(&mut self, digit: u8, now: Instant) {
        if digit <= 9 && self.digits.len() < Self::MAX_DIGITS {
            self.digits.push(char::from(b'0' + digit));
        }
        self.last = Some(now);
    }

    /// The digits typed so far, for the on-screen indicator.
    pub fn pending(&self) -> &str {
        &self.digits
    }

    /// Commits now (the user pressed `Activate`).
    pub fn commit(&mut self) -> Option<u32> {
        self.last = None;
        let n = std::mem::take(&mut self.digits).parse().ok();
        n.filter(|&n| n > 0)
    }

    /// Commits if the timeout elapsed; call it from a timer.
    pub fn poll(&mut self, now: Instant) -> Option<u32> {
        match self.last {
            Some(last) if now.duration_since(last) >= Self::COMMIT_AFTER => self.commit(),
            _ => None,
        }
    }
}

/// Holding up/down while playing must not open dozens of streams: after more than 3 presses
/// within 500 ms, steps are accumulated and applied once on release.
#[derive(Debug, Default)]
pub struct ZapThrottle {
    presses: Vec<Instant>,
    deferred: i32,
}

impl ZapThrottle {
    pub const WINDOW: Duration = Duration::from_millis(500);
    pub const MAX_IMMEDIATE: usize = 3;

    /// Returns the step to apply now, or `None` when it is deferred until release.
    pub fn press(&mut self, step: i32, now: Instant) -> Option<i32> {
        self.presses
            .retain(|t| now.duration_since(*t) < Self::WINDOW);
        self.presses.push(now);
        if self.deferred == 0 && self.presses.len() <= Self::MAX_IMMEDIATE {
            Some(step)
        } else {
            self.deferred += step;
            None
        }
    }

    /// The accumulated steps to apply when the key is released.
    pub fn release(&mut self) -> Option<i32> {
        self.presses.clear();
        let steps = std::mem::take(&mut self.deferred);
        (steps != 0).then_some(steps)
    }
}
