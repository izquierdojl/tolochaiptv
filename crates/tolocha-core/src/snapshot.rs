//! Immutable parsed playlist shared across threads (data-model.md PlaylistSnapshot).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::identity::ChannelKey;
use crate::model::{Channel, Group, LoadOutcome};

/// Result of parsing a playlist. Published atomically; the UI never sees a partial state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistSnapshot {
    /// Channels ordered by group, then by appearance.
    pub channels: Vec<Channel>,
    pub groups: Vec<Group>,
    pub by_key: HashMap<ChannelKey, u32>,
    pub by_number: HashMap<u32, u32>,
    pub report: LoadOutcome,
}

impl PlaylistSnapshot {
    /// Groups, orders, de-duplicates and identifies parsed entries (data-model.md Channel).
    pub fn build(parsed: crate::m3u::ParsedEntries) -> Self {
        use std::collections::HashSet;

        use crate::identity::{KeyInput, derive_keys};
        use crate::m3u::detect_protocol;
        use crate::normalize::normalize_name;
        use crate::redact::SecretUrl;

        // Groups in order of first appearance; entries bucketed per group.
        let mut group_index: HashMap<String, usize> = HashMap::new();
        let mut buckets: Vec<(String, Vec<crate::m3u::RawEntry>)> = Vec::new();
        let mut seen: HashSet<(String, String, String)> = HashSet::new();
        let mut duplicates = 0u32;
        for entry in parsed.entries {
            if !seen.insert((entry.group.clone(), entry.name.clone(), entry.url.clone())) {
                duplicates += 1;
                continue;
            }
            let gi = *group_index.entry(entry.group.clone()).or_insert_with(|| {
                buckets.push((entry.group.clone(), Vec::new()));
                buckets.len() - 1
            });
            buckets[gi].1.push(entry);
        }

        let total: usize = buckets.iter().map(|(_, b)| b.len()).sum();
        let mut chno_count: HashMap<u32, u32> = HashMap::new();
        for e in buckets.iter().flat_map(|(_, b)| b) {
            if let Some(n) = e.chno {
                *chno_count.entry(n).or_default() += 1;
            }
        }

        let keys = {
            let inputs: Vec<KeyInput<'_>> = buckets
                .iter()
                .flat_map(|(g, b)| {
                    b.iter().map(move |e| KeyInput {
                        name: &e.name,
                        tvg_id: e.tvg_id.as_deref(),
                        group: g,
                    })
                })
                .collect();
            derive_keys(&inputs)
        };

        let mut channels = Vec::with_capacity(total);
        let mut groups = Vec::with_capacity(buckets.len());
        let mut keys = keys.into_iter();
        for (position, (name, entries)) in buckets.into_iter().enumerate() {
            let start = to_u32(channels.len());
            for e in entries {
                let index = to_u32(channels.len());
                let number = e
                    .chno
                    .filter(|n| chno_count.get(n) == Some(&1))
                    .unwrap_or(index + 1);
                channels.push(Channel {
                    index,
                    search_key: normalize_name(&e.name),
                    protocol: detect_protocol(&e.url),
                    key: keys.next().unwrap_or(ChannelKey::Id(String::new())),
                    name: e.name,
                    url: SecretUrl::new(e.url),
                    group: to_u32(position),
                    logo: e.logo,
                    tvg_id: e.tvg_id,
                    number,
                    user_agent: e.user_agent,
                    referrer: e.referrer,
                });
            }
            groups.push(Group {
                name,
                position: to_u32(position),
                channel_range: start..to_u32(channels.len()),
            });
        }

        let by_key = channels.iter().map(|c| (c.key.clone(), c.index)).collect();
        let mut by_number = HashMap::with_capacity(channels.len());
        for c in &channels {
            by_number.entry(c.number).or_insert(c.index);
        }
        let report = LoadOutcome::Ok {
            channels: to_u32(channels.len()),
            skipped: parsed.skipped,
            duplicates,
        };
        Self {
            channels,
            groups,
            by_key,
            by_number,
            report,
        }
    }

    /// Finds a stored key, accepting `name:<base>` when its tie-break no longer exists (FR-035).
    pub fn find(&self, key: &ChannelKey) -> Option<u32> {
        self.by_key
            .get(key)
            .or_else(|| self.by_key.get(&key.without_tie_break()))
            .copied()
    }

    pub fn channel(&self, index: u32) -> Option<&Channel> {
        self.channels.get(index as usize)
    }
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
