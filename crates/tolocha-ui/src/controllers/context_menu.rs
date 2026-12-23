//! Context menu of a channel row (contracts/input-actions.md `ContextMenu`): favorite on/off,
//! "Mover" in Favoritos and "Borrar historial" in Vistos recientemente (FR-028, FR-029, FR-032).

use crate::controllers::browse::{GroupRef, Target};
use crate::input::{Action, Direction};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    AddFavorite,
    RemoveFavorite,
    Move,
    /// The programmes of the channel; only with a guide.
    Schedule,
    /// A video left halfway, without going on from there.
    FromStart,
    MarkWatched,
    MarkUnwatched,
    ClearHistory,
}

/// What the menu offers about the film or episode of the row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VideoItems {
    /// It was left halfway.
    pub resumable: bool,
    /// It is a video not seen to the end.
    pub can_mark_watched: bool,
    /// It has a mark that can be removed.
    pub can_mark_unwatched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEffect {
    None,
    Changed,
    Chosen(MenuItem),
    Close,
}

#[derive(Debug, Clone)]
pub struct ContextMenu {
    target: Target,
    items: Vec<MenuItem>,
    focused: usize,
}

impl ContextMenu {
    /// The menu for `target`, or `None` when it would be empty.
    /// `favorites` is the number of favorites (moving needs two).
    pub fn for_target(
        target: Target,
        is_favorite: bool,
        favorites: usize,
        video: VideoItems,
    ) -> Option<Self> {
        Self::for_row(target, is_favorite, favorites, video, false)
    }

    /// As [`for_target`](Self::for_target), for a channel that may have programmes.
    pub fn for_row(
        target: Target,
        is_favorite: bool,
        favorites: usize,
        video: VideoItems,
        schedule: bool,
    ) -> Option<Self> {
        let mut items = Vec::new();
        if is_favorite {
            items.push(MenuItem::RemoveFavorite);
        } else if target.channel.is_some() {
            items.push(MenuItem::AddFavorite);
        }
        if target.group == GroupRef::Favorites && favorites >= 2 {
            items.push(MenuItem::Move);
        }
        if schedule && target.channel.is_some() {
            items.push(MenuItem::Schedule);
        }
        if video.resumable && target.channel.is_some() {
            items.push(MenuItem::FromStart);
        }
        if video.can_mark_watched {
            items.push(MenuItem::MarkWatched);
        }
        if video.can_mark_unwatched {
            items.push(MenuItem::MarkUnwatched);
        }
        if target.group == GroupRef::Recent {
            items.push(MenuItem::ClearHistory);
        }
        (!items.is_empty()).then_some(Self {
            target,
            items,
            focused: 0,
        })
    }

    pub fn target(&self) -> &Target {
        &self.target
    }
    pub fn items(&self) -> &[MenuItem] {
        &self.items
    }
    pub fn focused(&self) -> usize {
        self.focused
    }

    pub fn choose(&mut self, index: usize) -> MenuEffect {
        match self.items.get(index) {
            Some(&item) => {
                self.focused = index;
                MenuEffect::Chosen(item)
            }
            None => MenuEffect::None,
        }
    }

    pub fn apply(&mut self, action: Action) -> MenuEffect {
        match action {
            Action::MoveFocus(Direction::Up | Direction::Previous) if self.focused > 0 => {
                self.focused -= 1;
                MenuEffect::Changed
            }
            Action::MoveFocus(Direction::Down | Direction::Next)
                if self.focused + 1 < self.items.len() =>
            {
                self.focused += 1;
                MenuEffect::Changed
            }
            Action::Activate => self.choose(self.focused),
            Action::Back | Action::ContextMenu => MenuEffect::Close,
            _ => MenuEffect::None,
        }
    }
}
