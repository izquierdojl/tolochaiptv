//! Favorites of one playlist (FR-028, FR-029, FR-035; data-model.md Favorite).

use std::collections::HashSet;

use crate::identity::{self, ChannelKey};
use crate::model::{Favorite, PlaylistId};
use crate::snapshot::PlaylistSnapshot;

/// Derived against the current snapshot (data-model.md Favorite.state).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FavoriteState {
    /// Index of the channel in the snapshot.
    Available(u32),
    /// Shown as "No disponible"; it can be removed and comes back if the channel reappears.
    NotAvailable,
}

/// Ordered favorites; positions are always compact (0..n).
#[derive(Debug, Clone)]
pub struct Favorites {
    playlist: PlaylistId,
    items: Vec<Favorite>,
}

impl Favorites {
    /// Orders stored favorites by position, drops duplicate keys and compacts positions.
    pub fn new(playlist: PlaylistId, mut stored: Vec<Favorite>) -> Self {
        stored.sort_by_key(|f| f.position);
        let mut seen = HashSet::new();
        stored.retain(|f| seen.insert(f.key.clone()));
        let mut favorites = Self {
            playlist,
            items: stored,
        };
        favorites.compact();
        favorites
    }

    pub fn playlist(&self) -> PlaylistId {
        self.playlist
    }

    pub fn items(&self) -> &[Favorite] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn contains(&self, key: &ChannelKey) -> bool {
        self.items.iter().any(|f| &f.key == key)
    }

    /// Adds the channel at the end, or removes it. Returns whether it is now a favorite.
    pub fn toggle(&mut self, key: ChannelKey, name: &str) -> bool {
        if self.remove(&key) {
            return false;
        }
        self.items.push(Favorite {
            playlist_id: self.playlist,
            key,
            position: 0,
            last_known_name: name.to_owned(),
        });
        self.compact();
        true
    }

    pub fn remove(&mut self, key: &ChannelKey) -> bool {
        let before = self.items.len();
        self.items.retain(|f| &f.key != key);
        self.compact();
        self.items.len() != before
    }

    /// Moves the favorite at `from` to `to`. Returns `false` when nothing changes.
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        if from == to || from >= self.items.len() || to >= self.items.len() {
            return false;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.compact();
        true
    }

    /// Puts the listed keys first, in that order; the rest keep their relative order.
    pub fn reorder(&mut self, order: &[ChannelKey]) {
        let mut rest = std::mem::take(&mut self.items);
        let mut ordered = Vec::with_capacity(rest.len());
        for key in order {
            if let Some(i) = rest.iter().position(|f| &f.key == key) {
                ordered.push(rest.remove(i));
            }
        }
        ordered.append(&mut rest);
        self.items = ordered;
        self.compact();
    }

    /// State of each favorite, in order, against `snapshot`.
    pub fn resolve(&self, snapshot: &PlaylistSnapshot) -> Vec<FavoriteState> {
        self.items
            .iter()
            .map(|f| match identity::resolve(snapshot, &f.key) {
                Some(index) => FavoriteState::Available(index),
                None => FavoriteState::NotAvailable,
            })
            .collect()
    }

    /// Stores the current name of available favorites. Returns whether anything changed.
    pub fn refresh_names(&mut self, snapshot: &PlaylistSnapshot) -> bool {
        let mut changed = false;
        for f in &mut self.items {
            if let Some(channel) =
                identity::resolve(snapshot, &f.key).and_then(|i| snapshot.channel(i))
                && channel.name != f.last_known_name
            {
                f.last_known_name.clone_from(&channel.name);
                changed = true;
            }
        }
        changed
    }

    fn compact(&mut self) {
        for (position, f) in (0u32..).zip(self.items.iter_mut()) {
            f.position = position;
        }
    }
}
