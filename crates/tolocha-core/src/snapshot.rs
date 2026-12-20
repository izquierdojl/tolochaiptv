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
