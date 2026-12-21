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

/// What key derivation needs from each channel.
#[derive(Debug, Clone, Copy)]
pub struct KeyInput<'a> {
    pub name: &'a str,
    pub tvg_id: Option<&'a str>,
    pub group: &'a str,
}

/// Derives a unique key for each channel, in order (data-model.md ChannelKey):
/// unique `tvg-id` → `id:`; otherwise `name:<base>`, tie-broken by group and then by order of
/// appearance within the group.
pub fn derive_keys<'a>(channels: &[KeyInput<'a>]) -> Vec<ChannelKey> {
    use std::collections::HashMap;

    use crate::normalize::{normalize_name, strip_quality_suffixes};

    let mut id_count: HashMap<&'a str, u32> = HashMap::new();
    for c in channels {
        if let Some(id) = c.tvg_id {
            *id_count.entry(id).or_default() += 1;
        }
    }
    let unique_id = |c: &KeyInput<'a>| -> Option<&'a str> {
        c.tvg_id.filter(|id| id_count.get(id) == Some(&1))
    };

    let bases: Vec<Option<(String, String)>> = channels
        .iter()
        .map(|c| {
            unique_id(c).is_none().then(|| {
                let normalized = normalize_name(c.name);
                (
                    strip_quality_suffixes(&normalized).to_owned(),
                    normalize_name(c.group),
                )
            })
        })
        .collect();
    let mut base_count: HashMap<&str, u32> = HashMap::new();
    let mut pair_count: HashMap<(&str, &str), u32> = HashMap::new();
    for (base, group) in bases.iter().flatten() {
        *base_count.entry(base).or_default() += 1;
        *pair_count.entry((base, group)).or_default() += 1;
    }

    let mut ordinal: HashMap<(&str, &str), u32> = HashMap::new();
    channels
        .iter()
        .zip(&bases)
        .map(|(c, base)| match (unique_id(c), base) {
            (Some(id), _) => ChannelKey::Id(id.to_owned()),
            (None, Some((base, group))) => {
                if base_count[base.as_str()] == 1 {
                    ChannelKey::Name {
                        base: base.clone(),
                        group: None,
                        ordinal: None,
                    }
                } else if pair_count[&(base.as_str(), group.as_str())] == 1 {
                    ChannelKey::Name {
                        base: base.clone(),
                        group: Some(group.clone()),
                        ordinal: None,
                    }
                } else {
                    let n = ordinal.entry((base, group)).or_default();
                    *n += 1;
                    ChannelKey::Name {
                        base: base.clone(),
                        group: Some(group.clone()),
                        ordinal: Some(*n),
                    }
                }
            }
            (None, None) => ChannelKey::Name {
                base: String::new(),
                group: None,
                ordinal: None,
            },
        })
        .collect()
}

/// Finds the channel a stored key refers to in `snapshot` (data-model.md "Conciliación al
/// actualizar"). A tie-broken key falls back to fewer tie-breakers when the duplicates that
/// required them are gone; `None` means the channel is not available (FR-035).
pub fn resolve(snapshot: &crate::snapshot::PlaylistSnapshot, key: &ChannelKey) -> Option<u32> {
    if let Some(&index) = snapshot.by_key.get(key) {
        return Some(index);
    }
    let ChannelKey::Name {
        base,
        group,
        ordinal,
    } = key
    else {
        return None;
    };
    if ordinal.is_some() {
        let without_ordinal = ChannelKey::Name {
            base: base.clone(),
            group: group.clone(),
            ordinal: None,
        };
        if let Some(&index) = snapshot.by_key.get(&without_ordinal) {
            return Some(index);
        }
    }
    if group.is_some() {
        return snapshot.by_key.get(&key.without_tie_break()).copied();
    }
    None
}
