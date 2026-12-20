//! Stable channel identity (data-model.md ChannelKey; FR-034).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Stable identity of a channel within a playlist. The URL is never part of it.
///
/// Text form: `id:<tvg_id>` or `name:<base>[#<group>[#<n>]]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ChannelKey {
    /// The playlist's `tvg-id`, when present and unique in the playlist.
    Id(String),
    /// Normalized name without quality suffixes, with optional tie-breakers.
    Name {
        base: String,
        group: Option<String>,
        ordinal: Option<u32>,
    },
}

impl ChannelKey {
    /// The key without tie-breakers (`name:<base>`), used when a duplicate disappears.
    pub fn without_tie_break(&self) -> Self {
        match self {
            Self::Id(id) => Self::Id(id.clone()),
            Self::Name { base, .. } => Self::Name {
                base: base.clone(),
                group: None,
                ordinal: None,
            },
        }
    }
}

impl fmt::Display for ChannelKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Id(id) => write!(f, "id:{id}"),
            Self::Name {
                base,
                group,
                ordinal,
            } => {
                write!(f, "name:{base}")?;
                if let Some(group) = group {
                    write!(f, "#{group}")?;
                    if let Some(n) = ordinal {
                        write!(f, "#{n}")?;
                    }
                }
                Ok(())
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid channel key")]
pub struct ChannelKeyParseError;

impl FromStr for ChannelKey {
    type Err = ChannelKeyParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if let Some(id) = s.strip_prefix("id:") {
            return Ok(Self::Id(id.to_owned()));
        }
        let rest = s.strip_prefix("name:").ok_or(ChannelKeyParseError)?;
        // Normalized names and groups never contain '#' (it is a separator to normalize_name).
        let mut parts = rest.splitn(3, '#');
        let base = parts.next().unwrap_or_default().to_owned();
        let group = parts.next().map(str::to_owned);
        let ordinal = match parts.next() {
            Some(n) => Some(n.parse().map_err(|_| ChannelKeyParseError)?),
            None => None,
        };
        Ok(Self::Name {
            base,
            group,
            ordinal,
        })
    }
}
