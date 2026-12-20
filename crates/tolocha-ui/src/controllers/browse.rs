//! Groups → Channels navigation (FR-011, FR-012).
//!
//! TV and desktop show both columns side by side; the compact layout shows one screen at a time
//! (groups, then channels) and `Back` returns to the groups.

use std::collections::HashSet;
use std::sync::Arc;

use tolocha_core::navigator::Navigator;
use tolocha_core::snapshot::PlaylistSnapshot;

use crate::input::{Action, Direction};

/// Buttons of the top bar, left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopBarItem {
    Search,
    AddPlaylist,
}

const TOP_BAR: &[TopBarItem] = &[TopBarItem::Search, TopBarItem::AddPlaylist];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    TopBar,
    Groups,
    Channels,
}

/// What the app must do after an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowseEffect {
    None,
    /// Focus or selection changed: refresh the view.
    Changed,
    /// The visible channel list changed: rebuild the channels model.
    GroupChanged,
    /// Play the channel at this index of the snapshot.
    Play(u32),
    TopBar(TopBarItem),
    /// `/`, Ctrl+F or the search key (FR-023).
    OpenSearch,
    /// `Back` at the top level (Android leaves the app).
    Exit,
}

#[derive(Debug, Clone)]
pub struct Browse {
    snapshot: Arc<PlaylistSnapshot>,
    hidden: HashSet<String>,
    /// Indexes into `snapshot.groups`: non-empty groups in list order, "Sin grupo" last.
    groups: Vec<usize>,
    group: usize,
    channel: usize,
    column: Column,
    top: usize,
    compact: bool,
    /// Compact layout only: the channels screen is showing.
    showing_channels: bool,
}

impl Browse {
    pub fn new(snapshot: Arc<PlaylistSnapshot>, compact: bool) -> Self {
        Self::with_hidden(snapshot, HashSet::new(), compact)
    }

    /// `hidden` holds the normalized names of the hidden groups (FR-038).
    pub fn with_hidden(
        snapshot: Arc<PlaylistSnapshot>,
        hidden: HashSet<String>,
        compact: bool,
    ) -> Self {
        let groups = visible_groups(&snapshot, &hidden);
        Self {
            hidden,
            snapshot,
            groups,
            group: 0,
            channel: 0,
            column: if compact {
                Column::Groups
            } else {
                Column::Channels
            },
            top: 0,
            compact,
            showing_channels: false,
        }
    }

    /// Replaces the snapshot (after a refresh), keeping the selected group when it still exists.
    pub fn set_snapshot(&mut self, snapshot: Arc<PlaylistSnapshot>) {
        let current = self.current_group().map(|g| g.name.clone());
        self.snapshot = snapshot;
        self.groups = visible_groups(&self.snapshot, &self.hidden);
        self.group = current
            .and_then(|name| {
                self.groups
                    .iter()
                    .position(|&g| self.snapshot.groups[g].name == name)
            })
            .unwrap_or(0);
        self.channel = self.channel.min(self.channel_count().saturating_sub(1));
    }

    pub fn set_compact(&mut self, compact: bool) {
        self.compact = compact;
        if !compact {
            self.showing_channels = false;
        }
    }

    pub fn snapshot(&self) -> &Arc<PlaylistSnapshot> {
        &self.snapshot
    }
    pub fn column(&self) -> Column {
        self.column
    }
    pub fn compact(&self) -> bool {
        self.compact
    }
    pub fn showing_channels(&self) -> bool {
        self.showing_channels
    }
    pub fn group_index(&self) -> usize {
        self.group
    }
    pub fn channel_index(&self) -> usize {
        self.channel
    }
    /// Index of the focused top bar button.
    pub fn top_bar_index(&self) -> usize {
        self.top
    }

    /// Per-group hidden flags for the search (FR-027).
    pub fn hidden_mask(&self) -> Vec<bool> {
        Navigator::new(Arc::clone(&self.snapshot), &self.hidden)
            .hidden_mask()
            .to_vec()
    }

    /// Index into `snapshot.groups` of the selected group.
    pub fn current_group_index(&self) -> Option<u32> {
        self.groups
            .get(self.group)
            .and_then(|&g| u32::try_from(g).ok())
    }

    /// Selects and focuses a channel, e.g. after playing it from the search. Returns
    /// `GroupChanged` when its group was not the selected one.
    pub fn reveal(&mut self, channel: u32) -> BrowseEffect {
        let Some(group) = self.snapshot.channel(channel).map(|c| c.group as usize) else {
            return BrowseEffect::None;
        };
        let Some(position) = self.groups.iter().position(|&g| g == group) else {
            return BrowseEffect::None;
        };
        let start = self.snapshot.groups[group].channel_range.start;
        let effect = if position == self.group {
            BrowseEffect::Changed
        } else {
            BrowseEffect::GroupChanged
        };
        self.group = position;
        self.channel = (channel - start) as usize;
        self.column = Column::Channels;
        if self.compact {
            self.showing_channels = true;
        }
        effect
    }

    pub fn top_bar_item(&self) -> TopBarItem {
        TOP_BAR[self.top.min(TOP_BAR.len() - 1)]
    }

    /// Visible groups (indexes into `snapshot.groups`).
    pub fn visible_groups(&self) -> &[usize] {
        &self.groups
    }

    pub fn current_group(&self) -> Option<&tolocha_core::model::Group> {
        self.groups
            .get(self.group)
            .and_then(|&g| self.snapshot.groups.get(g))
    }

    /// Snapshot indexes of the channels in the selected group.
    pub fn channel_range(&self) -> std::ops::Range<u32> {
        self.current_group()
            .map(|g| g.channel_range.clone())
            .unwrap_or(0..0)
    }

    fn channel_count(&self) -> usize {
        self.channel_range().len()
    }

    /// Snapshot index of the focused channel.
    pub fn focused_channel(&self) -> Option<u32> {
        let range = self.channel_range();
        let index = range.start + u32::try_from(self.channel).ok()?;
        range.contains(&index).then_some(index)
    }

    pub fn apply(&mut self, action: Action) -> BrowseEffect {
        match action {
            Action::MoveFocus(dir) => self.move_focus(dir),
            Action::Activate => self.activate(),
            Action::Back => self.back(),
            Action::OpenSearch => BrowseEffect::OpenSearch,
            _ => BrowseEffect::None,
        }
    }

    /// Pointer or touch selection of a group.
    pub fn select_group(&mut self, index: usize) -> BrowseEffect {
        if index >= self.groups.len() {
            return BrowseEffect::None;
        }
        self.column = Column::Groups;
        let effect = self.set_group(index);
        self.activate_group();
        effect.max_with(BrowseEffect::Changed)
    }

    /// Pointer or touch activation of a channel.
    pub fn select_channel(&mut self, index: usize) -> BrowseEffect {
        if index >= self.channel_count() {
            return BrowseEffect::None;
        }
        self.column = Column::Channels;
        self.channel = index;
        self.focused_channel()
            .map_or(BrowseEffect::None, BrowseEffect::Play)
    }

    fn move_focus(&mut self, dir: Direction) -> BrowseEffect {
        match (self.column, dir) {
            (Column::TopBar, Direction::Left | Direction::Previous) => {
                self.top = self.top.saturating_sub(1);
                BrowseEffect::Changed
            }
            (Column::TopBar, Direction::Right | Direction::Next) => {
                self.top = (self.top + 1).min(TOP_BAR.len() - 1);
                BrowseEffect::Changed
            }
            (Column::TopBar, Direction::Down) => {
                self.column = if !self.compact || self.showing_channels {
                    Column::Channels
                } else {
                    Column::Groups
                };
                if self.groups.is_empty() {
                    self.column = Column::TopBar;
                }
                BrowseEffect::Changed
            }
            (Column::TopBar, Direction::Up) => BrowseEffect::None,
            (Column::Groups, Direction::Up) if self.group == 0 => self.enter_top_bar(),
            (Column::Groups, Direction::Up) => self.set_group(self.group - 1),
            (Column::Groups, Direction::Down) => {
                self.set_group((self.group + 1).min(self.groups.len().saturating_sub(1)))
            }
            (Column::Groups, Direction::Right | Direction::Next) if !self.compact => {
                self.enter_channels()
            }
            (Column::Channels, Direction::Up) if self.channel == 0 => self.enter_top_bar(),
            (Column::Channels, Direction::Up) => {
                self.channel -= 1;
                BrowseEffect::Changed
            }
            (Column::Channels, Direction::Down) => {
                let last = self.channel_count().saturating_sub(1);
                if self.channel < last {
                    self.channel += 1;
                    BrowseEffect::Changed
                } else {
                    BrowseEffect::None
                }
            }
            (Column::Channels, Direction::Left | Direction::Previous) if !self.compact => {
                self.column = Column::Groups;
                BrowseEffect::Changed
            }
            _ => BrowseEffect::None,
        }
    }

    fn activate(&mut self) -> BrowseEffect {
        match self.column {
            Column::TopBar => BrowseEffect::TopBar(self.top_bar_item()),
            Column::Groups => {
                self.activate_group();
                BrowseEffect::Changed
            }
            Column::Channels => self
                .focused_channel()
                .map_or(BrowseEffect::None, BrowseEffect::Play),
        }
    }

    fn back(&mut self) -> BrowseEffect {
        match self.column {
            Column::Channels if self.compact => {
                self.showing_channels = false;
                self.column = Column::Groups;
                BrowseEffect::Changed
            }
            Column::Channels => {
                self.column = Column::Groups;
                BrowseEffect::Changed
            }
            Column::TopBar => {
                self.column = if self.compact && !self.showing_channels {
                    Column::Groups
                } else {
                    Column::Channels
                };
                BrowseEffect::Changed
            }
            Column::Groups => BrowseEffect::Exit,
        }
    }

    fn activate_group(&mut self) {
        if self.channel_count() > 0 {
            self.column = Column::Channels;
            if self.compact {
                self.showing_channels = true;
            }
        }
    }

    fn enter_channels(&mut self) -> BrowseEffect {
        if self.channel_count() == 0 {
            return BrowseEffect::None;
        }
        self.column = Column::Channels;
        BrowseEffect::Changed
    }

    fn enter_top_bar(&mut self) -> BrowseEffect {
        self.column = Column::TopBar;
        BrowseEffect::Changed
    }

    fn set_group(&mut self, index: usize) -> BrowseEffect {
        if index == self.group {
            return BrowseEffect::None;
        }
        self.group = index;
        self.channel = 0;
        BrowseEffect::GroupChanged
    }
}

impl BrowseEffect {
    /// `GroupChanged` implies `Changed`.
    fn max_with(self, other: Self) -> Self {
        if self == Self::GroupChanged {
            self
        } else {
            other
        }
    }
}

fn visible_groups(snapshot: &Arc<PlaylistSnapshot>, hidden: &HashSet<String>) -> Vec<usize> {
    Navigator::new(Arc::clone(snapshot), hidden)
        .visible_groups()
        .iter()
        .map(|&g| g as usize)
        .collect()
}
