//! Search over a snapshot: accent and case insensitive, partial matches and up to one typo from
//! 4 characters (two from 8), ranked exact > prefix > contains > approximate, then by channel
//! number (FR-023…FR-027; research.md R-08).

pub mod osa;

use std::sync::Arc;

use crate::normalize::{normalize_name, strip_quality_suffixes};
use crate::ports::CancelToken;
use crate::snapshot::PlaylistSnapshot;

/// Where to search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The whole active playlist.
    All,
    /// One group (index into `PlaylistSnapshot::groups`).
    Group(u32),
}

/// How a channel matched; the order is the ranking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchKind {
    Exact,
    Prefix,
    Contains,
    Approximate,
}

/// A normalized query word.
struct QueryToken<'a> {
    text: &'a str,
    chars: Vec<char>,
}

/// How often a long query checks for cancellation.
const CANCEL_CHECK_EVERY: usize = 2048;

/// Pre-normalized tokens of every channel name in one contiguous buffer.
#[derive(Debug, Clone)]
pub struct SearchIndex {
    snapshot: Arc<PlaylistSnapshot>,
    chars: Vec<char>,
    /// `(start, len)` of each token in `chars`.
    tokens: Vec<(u32, u16)>,
    /// Range of `tokens` owned by each channel.
    channel_tokens: Vec<(u32, u32)>,
}

/// Typos allowed for a query token of `len` characters.
fn allowed_typos(len: usize) -> usize {
    match len {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    }
}

impl SearchIndex {
    /// Builds the index; run it on a worker thread (about 50 000 names).
    pub fn build(snapshot: Arc<PlaylistSnapshot>) -> Self {
        let mut chars = Vec::new();
        let mut tokens = Vec::new();
        let mut channel_tokens = Vec::with_capacity(snapshot.channels.len());
        for channel in &snapshot.channels {
            let first = u32::try_from(tokens.len()).unwrap_or(u32::MAX);
            for token in channel.search_key.split(' ').filter(|t| !t.is_empty()) {
                let start = u32::try_from(chars.len()).unwrap_or(u32::MAX);
                chars.extend(token.chars());
                let len = u16::try_from(token.chars().count()).unwrap_or(u16::MAX);
                tokens.push((start, len));
            }
            let last = u32::try_from(tokens.len()).unwrap_or(u32::MAX);
            channel_tokens.push((first, last));
        }
        Self {
            snapshot,
            chars,
            tokens,
            channel_tokens,
        }
    }

    pub fn snapshot(&self) -> &Arc<PlaylistSnapshot> {
        &self.snapshot
    }

    /// Snapshot indexes of the matching channels, best first. `hidden[g]` excludes group `g`
    /// (FR-027). Returns `None` when cancelled.
    pub fn query(
        &self,
        query: &str,
        scope: Scope,
        hidden: &[bool],
        cancel: &CancelToken,
    ) -> Option<Vec<u32>> {
        let q = normalize_name(query);
        if q.is_empty() {
            return Some(Vec::new());
        }
        let q_tokens: Vec<QueryToken<'_>> = q
            .split(' ')
            .filter(|t| !t.is_empty())
            .map(|text| QueryToken {
                text,
                chars: text.chars().collect(),
            })
            .collect();
        let range = match scope {
            Scope::All => 0..self.snapshot.channels.len(),
            Scope::Group(g) => match self.snapshot.groups.get(g as usize) {
                Some(group) => group.channel_range.start as usize..group.channel_range.end as usize,
                None => return Some(Vec::new()),
            },
        };
        let mut found: Vec<(MatchKind, u32, u32)> = Vec::new();
        for (n, i) in range.enumerate() {
            if n % CANCEL_CHECK_EVERY == 0 && cancel.is_cancelled() {
                return None;
            }
            let Some(channel) = self.snapshot.channels.get(i) else {
                break;
            };
            if hidden.get(channel.group as usize).copied().unwrap_or(false) {
                continue;
            }
            if let Some(kind) = self.matches(i, &channel.search_key, &q, &q_tokens) {
                found.push((kind, channel.number, channel.index));
            }
        }
        found.sort_unstable();
        Some(found.into_iter().map(|(_, _, index)| index).collect())
    }

    fn matches(
        &self,
        channel: usize,
        key: &str,
        q: &str,
        q_tokens: &[QueryToken<'_>],
    ) -> Option<MatchKind> {
        if key == q || strip_quality_suffixes(key) == q {
            Some(MatchKind::Exact)
        } else if key.starts_with(q) {
            Some(MatchKind::Prefix)
        } else if key.contains(q) {
            Some(MatchKind::Contains)
        } else if self.approximate(channel, key, q_tokens) {
            Some(MatchKind::Approximate)
        } else {
            None
        }
    }

    /// Every query token is contained in the name or is within its allowed typos of a name
    /// token (or of the beginning of one, for partial words).
    fn approximate(&self, channel: usize, key: &str, q_tokens: &[QueryToken<'_>]) -> bool {
        let Some(&(first, last)) = self.channel_tokens.get(channel) else {
            return false;
        };
        let tokens = &self.tokens[first as usize..last as usize];
        q_tokens.iter().all(|q| {
            if key.contains(q.text) {
                return true;
            }
            let k = allowed_typos(q.chars.len());
            if k == 0 {
                return false;
            }
            let q = q.chars.as_slice();
            tokens.iter().any(|&(start, len)| {
                let len = usize::from(len);
                if len + k < q.len() {
                    return false;
                }
                let start = start as usize;
                let token = &self.chars[start..start + len];
                osa::osa_within(q, token, k).is_some()
                    || (len > q.len() && osa::osa_within(q, &token[..q.len()], k).is_some())
            })
        })
    }
}
