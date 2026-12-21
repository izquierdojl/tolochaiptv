//! Navigation over a snapshot: visible groups, channels of a group, circular neighbours and
//! jump by number (FR-011, FR-015, FR-016, FR-038).

use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use crate::normalize::normalize_name;
use crate::snapshot::PlaylistSnapshot;

#[derive(Debug, Clone)]
pub struct Navigator {
    snapshot: Arc<PlaylistSnapshot>,
    /// Indexes into `snapshot.groups`: non-empty, not hidden, list order, "Sin grupo" last.
    visible: Vec<u32>,
    /// `hidden[g]` for every group of the snapshot.
    hidden: Vec<bool>,
}

impl Navigator {
    /// `hidden` holds normalized group names (`Store::hidden_groups`).
    pub fn new(snapshot: Arc<PlaylistSnapshot>, hidden: &HashSet<String>) -> Self {
        let hidden: Vec<bool> = snapshot
            .groups
            .iter()
            .map(|g| hidden.contains(&group_norm(g)))
            .collect();
        let mut visible = Vec::new();
        let mut ungrouped = None;
        for (i, group) in snapshot.groups.iter().enumerate() {
            let Ok(index) = u32::try_from(i) else { break };
            if group.channel_range.is_empty() || hidden[i] {
                continue;
            }
            if group.is_ungrouped() {
                ungrouped = Some(index);
            } else {
                visible.push(index);
            }
        }
        visible.extend(ungrouped);
        Self {
            snapshot,
            visible,
            hidden,
        }
    }

    pub fn snapshot(&self) -> &Arc<PlaylistSnapshot> {
        &self.snapshot
    }

    pub fn visible_groups(&self) -> &[u32] {
        &self.visible
    }

    /// `hidden_mask()[g]` tells whether group `g` is hidden (used by the search).
    pub fn hidden_mask(&self) -> &[bool] {
        &self.hidden
    }

    /// Snapshot indexes of the channels of group `group` (empty if it does not exist).
    pub fn channels(&self, group: u32) -> Range<u32> {
        self.snapshot
            .groups
            .get(group as usize)
            .map_or(0..0, |g| g.channel_range.clone())
    }

    pub fn is_channel_hidden(&self, channel: u32) -> bool {
        self.snapshot
            .channel(channel)
            .is_none_or(|c| self.hidden.get(c.group as usize).copied().unwrap_or(true))
    }

    /// The channel `step` positions away within the same group, wrapping at both ends.
    pub fn neighbor(&self, channel: u32, step: i32) -> Option<u32> {
        let group = self.snapshot.channel(channel)?.group;
        let range = self.channels(group);
        let len = i64::from(range.end - range.start);
        if len == 0 {
            return None;
        }
        let offset = i64::from(channel - range.start);
        let next = (offset + i64::from(step)).rem_euclid(len);
        u32::try_from(next).ok().map(|n| range.start + n)
    }

    /// The channel with that number (data-model.md Channel.number), unless its group is hidden.
    pub fn by_number(&self, number: u32) -> Option<u32> {
        let index = *self.snapshot.by_number.get(&number)?;
        (!self.is_channel_hidden(index)).then_some(index)
    }
}

/// Key of a hidden group (data-model.md HiddenGroup.group_norm): the normalized name, without
/// removing quality words; "Sin grupo" is the empty string.
pub fn group_norm(group: &crate::model::Group) -> String {
    normalize_name(&group.name)
}
