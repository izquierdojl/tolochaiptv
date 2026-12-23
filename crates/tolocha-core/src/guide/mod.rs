//! The programme guide (specification 005, block A): what is read from an XMLTV file, how its
//! channels are matched with those of a playlist and when it is renewed.

pub mod matching;
pub mod schedule;
pub mod xmltv;

use crate::model::CertificateProblem;

/// Uncompressed size beyond which a file is not read further (research.md R-57).
pub const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Programmes stored for one playlist, counted after filtering.
pub const MAX_PROGRAMMES: u64 = 1_500_000;
pub const MAX_DESCRIPTION_CHARS: usize = 1000;
/// Titles, subtitles, categories and names.
const MAX_TEXT_CHARS: usize = 300;
/// What is kept of the guide, around the moment it is built (FR-008).
pub const WINDOW_PAST: i64 = 24 * 60 * 60;
pub const WINDOW_FUTURE: i64 = 7 * 24 * 60 * 60;

/// A channel as the guide declares it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GuideChannel {
    pub id: String,
    pub names: Vec<String>,
}

/// A programme; times are seconds since 1970, UTC.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Programme {
    pub start: i64,
    pub stop: Option<i64>,
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}

/// Why a guide could not be loaded. `Display` never contains the address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GuideError {
    #[error("could not connect")]
    Unreachable,
    #[error("timed out")]
    Timeout,
    #[error("HTTP status {0}")]
    HttpStatus(u16),
    #[error("the certificate of the server is not valid ({0:?})")]
    Certificate(CertificateProblem),
    #[error("not a programme guide")]
    NotAGuide,
    #[error("compression not supported")]
    UnsupportedFormat,
    #[error("the guide is too large")]
    TooLarge,
    #[error("no channel of the playlist is in the guide")]
    NoMatch,
    #[error("there is no space left")]
    NoSpace,
    #[error("read or write error")]
    Io,
    #[error("cancelled")]
    Cancelled,
}

/// What a guide that was loaded holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GuideSummary {
    pub channels: u32,
    pub programmes: u32,
    /// Programmes of the file that were not valid.
    pub discarded: u32,
    /// The file ended or broke before its end; what was read is kept.
    pub truncated: bool,
}

/// How the last attempt ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideOutcome {
    Ok(GuideSummary),
    Failed(GuideError),
}

/// Applies the rules of data-model.md to the programmes of one channel: a missing end is the
/// start of the next, an overlap ends the earlier one, what ends before it starts is dropped,
/// and only what touches the window around `now` stays. Every programme left has its end.
pub fn settle(mut programmes: Vec<Programme>, now: i64) -> Vec<Programme> {
    programmes.sort_by_key(|p| p.start);
    let mut settled: Vec<Programme> = Vec::with_capacity(programmes.len());
    let mut rest = programmes.into_iter().peekable();
    while let Some(mut programme) = rest.next() {
        let next = rest.peek().map(|p| p.start);
        let stop = match (programme.stop, next) {
            (Some(stop), Some(next)) if next > programme.start => stop.min(next),
            (Some(stop), _) => stop,
            (None, Some(next)) => next,
            (None, None) => continue,
        };
        let visible = stop > now - WINDOW_PAST && programme.start < now + WINDOW_FUTURE;
        if stop <= programme.start || !visible {
            continue;
        }
        // Two programmes with the same start: the later one in the file is dropped.
        if settled.last().is_some_and(|p| p.start == programme.start) {
            continue;
        }
        programme.stop = Some(stop);
        settled.push(programme);
    }
    settled
}
