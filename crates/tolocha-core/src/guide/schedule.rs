//! What is on now and next, when to look again, and when a guide is renewed (research.md R-61
//! and R-62).

use crate::model::{GuideMode, Timestamp};

/// A programme as the lists and the panel show it; seconds since 1970.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub title: String,
    pub start: i64,
    pub stop: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NowNext {
    /// The one before `current`: what is shown when watching behind the live point.
    pub previous: Option<Slot>,
    pub current: Option<Slot>,
    pub next: Option<Slot>,
}

/// From programmes sorted by start: the one on at `at` (the latest that started) and the first
/// one after it.
pub fn now_next(programmes: &[Slot], at: i64) -> NowNext {
    let after = programmes.partition_point(|p| p.start <= at);
    let mut started = programmes[..after].iter().rev();
    let last = started.next();
    NowNext {
        previous: started.next().cloned(),
        current: last.filter(|p| p.stop > at).cloned(),
        next: programmes.get(after).cloned(),
    }
}

impl NowNext {
    fn slots(&self) -> impl Iterator<Item = &Slot> {
        [&self.previous, &self.current, &self.next]
            .into_iter()
            .flatten()
    }

    /// The programme on at `at` and the one after it, among those held: it stays right
    /// between two readings, and shortly behind them.
    pub fn at(&self, at: i64) -> (Option<&Slot>, Option<&Slot>) {
        (
            self.slots().find(|p| p.start <= at && at < p.stop),
            self.slots().find(|p| p.start > at),
        )
    }

    /// Whether what is on has changed since it was read: time to read again.
    pub fn outdated(&self, at: i64) -> bool {
        self.current.as_ref().is_some_and(|p| p.stop <= at)
            || self.next.as_ref().is_some_and(|p| p.start <= at)
    }
}

/// Changes are looked at together in windows of this many seconds (FR-011 allows 30).
const STEP: i64 = 15;

/// The next moment at which something on screen changes: a programme ends or the next starts.
pub fn next_refresh<'a>(shown: impl Iterator<Item = &'a NowNext>, at: i64) -> Option<i64> {
    shown
        .flat_map(|n| {
            [
                n.current.as_ref().map(|p| p.stop),
                n.next.as_ref().map(|p| p.start),
            ]
        })
        .flatten()
        .filter(|t| *t > at)
        .min()
        .map(|t| t.div_euclid(STEP) * STEP + if t.rem_euclid(STEP) > 0 { STEP } else { 0 })
}

/// What decides whether a guide is due (data-model.md `playlists.guide_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuideState {
    pub mode: GuideMode,
    pub has_url: bool,
    pub success_at: Option<Timestamp>,
    pub attempted_at: Option<Timestamp>,
    /// Failures in a row.
    pub attempts: u32,
}

const HOUR: u64 = 60 * 60 * 1000;
const DAY: u64 = 24 * HOUR;
const MAX_ATTEMPTS: u32 = 3;

fn since(then: Timestamp, now: Timestamp) -> u64 {
    now.as_millis().abs_diff(then.as_millis())
}

/// Whether to renew now: once a day after a success; after a failure, an hour later, three
/// times in a row at most until a day has gone by.
pub fn guide_due(state: &GuideState, now: Timestamp) -> bool {
    let on = matches!(state.mode, GuideMode::Auto | GuideMode::Custom);
    if !on || !state.has_url {
        return false;
    }
    if state.attempts > 0
        && let Some(last) = state.attempted_at
    {
        let waited = since(last, now);
        return waited >= DAY || (state.attempts < MAX_ATTEMPTS && waited >= HOUR);
    }
    state.success_at.is_none_or(|at| since(at, now) >= DAY)
}

/// Records how an attempt ended.
pub fn after_attempt(state: &mut GuideState, success: bool, now: Timestamp) {
    let old = state.attempted_at.is_some_and(|at| since(at, now) >= DAY);
    state.attempted_at = Some(now);
    if success {
        state.success_at = Some(now);
        state.attempts = 0;
    } else {
        state.attempts = if old { 1 } else { state.attempts + 1 };
    }
}
