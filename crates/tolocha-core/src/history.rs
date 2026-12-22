//! Recently watched channels of one playlist (FR-030…FR-032; data-model.md HistoryEntry).

use std::collections::HashSet;

use crate::identity::ChannelKey;
use crate::model::{HistoryEntry, PlaylistId, Timestamp};
use crate::ports::{Store, StoreError};

/// Entries kept per playlist; the 51st evicts the oldest (FR-030).
pub const HISTORY_LIMIT: usize = 50;

/// Most recent first, one entry per channel.
#[derive(Debug, Clone)]
pub struct History {
    playlist: PlaylistId,
    entries: Vec<HistoryEntry>,
}

impl History {
    pub fn new(playlist: PlaylistId, mut stored: Vec<HistoryEntry>) -> Self {
        stored.sort_by_key(|e| std::cmp::Reverse(e.played_at));
        let mut seen = HashSet::new();
        stored.retain(|e| seen.insert(e.key.clone()));
        stored.truncate(HISTORY_LIMIT);
        Self {
            playlist,
            entries: stored,
        }
    }

    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    /// The channel to offer with "Continuar" (FR-031).
    pub fn last(&self) -> Option<&HistoryEntry> {
        self.entries.first()
    }

    pub fn record(&mut self, key: ChannelKey, name: &str, at: Timestamp) {
        self.entries.retain(|e| e.key != key);
        self.entries.insert(
            0,
            HistoryEntry {
                playlist_id: self.playlist,
                key,
                played_at: at,
                last_known_name: name.to_owned(),
            },
        );
        self.entries.truncate(HISTORY_LIMIT);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// "Borrar historial": what was watched recently and where the videos were left (FR-025).
pub fn clear_stored(store: &dyn Store, playlist: PlaylistId) -> Result<(), StoreError> {
    store.clear_history(playlist)?;
    store.clear_progress(playlist)
}
