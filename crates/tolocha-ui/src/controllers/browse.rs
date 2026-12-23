//! Groups → Channels navigation (FR-011, FR-012), with the special groups "Favoritos" and
//! "Vistos recientemente" first (FR-028…FR-032), the "Mover" mode for favorites (FR-029) and the
//! "Continuar" banner at start-up (FR-031).
//!
//! TV and desktop show both columns side by side; the compact layout shows one screen at a time
//! (groups, then channels) and `Back` returns to the groups.

use std::collections::HashSet;
use std::sync::Arc;

use tolocha_core::identity::ChannelKey;
use tolocha_core::navigator::Navigator;
use tolocha_core::snapshot::PlaylistSnapshot;

use crate::input::{Action, Direction};

/// Buttons of the top bar, left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopBarItem {
    Search,
    /// Playlist switcher and manager (FR-009); adding a playlist lives there.
    Playlists,
    Settings,
    /// The programme grid; only with a guide.
    Guide,
}

const TOP_BAR: &[TopBarItem] = &[
    TopBarItem::Search,
    TopBarItem::Playlists,
    TopBarItem::Settings,
];

const TOP_BAR_GUIDE: &[TopBarItem] = &[
    TopBarItem::Search,
    TopBarItem::Playlists,
    TopBarItem::Guide,
    TopBarItem::Settings,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    TopBar,
    /// The "Continuar: <canal>" banner.
    Resume,
    Groups,
    Channels,
}

/// A group in the groups column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupRef {
    Favorites,
    Recent,
    /// Index into `snapshot.groups`.
    Playlist(usize),
}

/// A row of a special group: a stored key, resolved against the current snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: ChannelKey,
    /// Current name, or the last known one when not available.
    pub name: String,
    /// Snapshot index, `None` when shown as "No disponible" (FR-035).
    pub channel: Option<u32>,
}

/// The rows of the selected group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rows<'a> {
    /// Snapshot indexes of a playlist group.
    Range(std::ops::Range<u32>),
    Entries(&'a [Entry]),
}

/// What the focused or clicked row refers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub key: ChannelKey,
    pub name: String,
    pub channel: Option<u32>,
    pub group: GroupRef,
    /// Position of the row in its group.
    pub row: usize,
}

/// What the app must do after an action.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// Mark or unmark this channel as favorite (FR-028).
    ToggleFavorite {
        key: ChannelKey,
        name: String,
    },
    /// Open the context menu for the focused row.
    ContextMenu(Target),
    /// "Mover" confirmed: the new order of the favorites (FR-029).
    Reordered(Vec<ChannelKey>),
    /// `Back` at the top level (Android leaves the app).
    Exit,
}

#[derive(Debug, Clone)]
struct Moving {
    /// Order before the move, restored on cancel.
    original: Vec<Entry>,
}

#[derive(Debug, Clone)]
pub struct Browse {
    snapshot: Arc<PlaylistSnapshot>,
    hidden: HashSet<String>,
    favorites: Vec<Entry>,
    recent: Vec<Entry>,
    favorite_keys: HashSet<ChannelKey>,
    resume: Option<Entry>,
    groups: Vec<GroupRef>,
    group: usize,
    channel: usize,
    column: Column,
    top: usize,
    /// The shown playlist has a programme guide.
    guide: bool,
    compact: bool,
    /// Compact layout only: the channels screen is showing.
    showing_channels: bool,
    moving: Option<Moving>,
    /// The single column over the video is in use; holds the layout to go back to.
    side: Option<bool>,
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
        let mut browse = Self {
            hidden,
            snapshot,
            favorites: Vec::new(),
            recent: Vec::new(),
            favorite_keys: HashSet::new(),
            resume: None,
            groups: Vec::new(),
            group: 0,
            channel: 0,
            column: if compact {
                Column::Groups
            } else {
                Column::Channels
            },
            top: 0,
            guide: false,
            compact,
            showing_channels: false,
            moving: None,
            side: None,
        };
        browse.groups = browse.build_groups();
        browse
    }

    /// Replaces the snapshot (after a refresh), keeping the selected group when it still exists.
    pub fn set_snapshot(&mut self, snapshot: Arc<PlaylistSnapshot>) {
        let focused = self.focused_target().map(|t| t.key);
        let current = self.current_group().map(|g| g.name.clone());
        let special = self
            .current_ref()
            .filter(|g| !matches!(g, GroupRef::Playlist(_)));
        self.snapshot = snapshot;
        self.groups = self.build_groups();
        self.group = special
            .and_then(|s| self.groups.iter().position(|&g| g == s))
            .or_else(|| {
                current.and_then(|name| {
                    self.groups.iter().position(|&g| {
                        matches!(g, GroupRef::Playlist(i) if self.snapshot.groups[i].name == name)
                    })
                })
            })
            .unwrap_or(0);
        // The same channel keeps the focus wherever it moved to within the group.
        if let Some(row) = focused.and_then(|key| self.row_of(&key)) {
            self.channel = row;
        }
        self.clamp_channel();
    }

    fn row_of(&self, key: &ChannelKey) -> Option<usize> {
        match self.rows() {
            Rows::Range(range) => range
                .clone()
                .position(|i| self.snapshot.channel(i).is_some_and(|c| &c.key == key)),
            Rows::Entries(entries) => entries.iter().position(|e| &e.key == key),
        }
    }

    /// The single column shown over the video (specification 003): folders or channels, without
    /// top bar nor "Continuar". Opens on the current folder, focused on `channel`.
    pub fn enter_side(&mut self, channel: u32) -> BrowseEffect {
        if self.side.is_none() {
            self.side = Some(self.compact);
        }
        self.compact = true;
        self.resume = None;
        self.moving = None;
        self.showing_channels = false;
        self.column = Column::Groups;
        self.return_to(channel)
    }

    /// Back to the layout of the main view.
    pub fn leave_side(&mut self) {
        if let Some(compact) = self.side.take() {
            self.moving = None;
            self.set_compact(compact);
            self.showing_channels = compact && self.column == Column::Channels;
        }
    }

    pub fn side(&self) -> bool {
        self.side.is_some()
    }

    /// Focuses `channel` in `folder`, the one it was chosen from, or wherever it now is.
    pub fn return_to_in(&mut self, folder: GroupRef, channel: u32) -> BrowseEffect {
        if let Some(position) = self.groups.iter().position(|&g| g == folder) {
            self.set_group(position);
        }
        match self.return_to(channel) {
            BrowseEffect::Changed => BrowseEffect::GroupChanged,
            other => other,
        }
    }

    /// Row of `channel` in the shown group.
    pub fn row_of_channel(&self, channel: u32) -> Option<usize> {
        match self.rows() {
            Rows::Range(range) => range
                .contains(&channel)
                .then(|| (channel - range.start) as usize),
            Rows::Entries(entries) => entries.iter().position(|e| e.channel == Some(channel)),
        }
    }

    /// Sets the resolved favorites and history. Keeps the selected group and, inside a special
    /// group, the focused channel. Returns `GroupChanged` when the shown rows may differ.
    pub fn set_specials(&mut self, favorites: Vec<Entry>, recent: Vec<Entry>) -> BrowseEffect {
        let current = self.current_ref();
        let focused_key = self.focused_target().map(|t| t.key);
        self.favorite_keys = favorites.iter().map(|e| e.key.clone()).collect();
        self.favorites = favorites;
        self.recent = recent;
        self.moving = None;
        self.groups = self.build_groups();
        match current.and_then(|c| self.groups.iter().position(|&g| g == c)) {
            Some(position) => self.group = position,
            None => {
                // The special group emptied: select what now sits at the same place.
                self.group = self.group.min(self.groups.len().saturating_sub(1));
                self.channel = 0;
            }
        }
        if let (Rows::Entries(entries), Some(key)) = (self.rows(), focused_key)
            && let Some(row) = entries.iter().position(|e| e.key == key)
        {
            self.channel = row;
        }
        self.clamp_channel();
        if self.channel_count() == 0 && self.column == Column::Channels && !self.compact {
            self.column = Column::Groups;
        }
        BrowseEffect::GroupChanged
    }

    /// Hidden groups changed (FR-038): rebuilds the groups, keeping the selection if visible.
    pub fn set_hidden(&mut self, hidden: HashSet<String>) -> BrowseEffect {
        self.hidden = hidden;
        let snapshot = Arc::clone(&self.snapshot);
        self.set_snapshot(snapshot);
        BrowseEffect::GroupChanged
    }

    pub fn hidden(&self) -> &HashSet<String> {
        &self.hidden
    }

    /// The "Continuar" banner (FR-031): shown and focused until something is played.
    pub fn set_resume(&mut self, resume: Option<Entry>) {
        self.resume = resume.filter(|e| e.channel.is_some());
        if self.resume.is_some() {
            self.column = Column::Resume;
        } else if self.column == Column::Resume {
            self.column = self.content_column();
        }
    }

    pub fn resume(&self) -> Option<&Entry> {
        self.resume.as_ref()
    }

    pub fn set_compact(&mut self, compact: bool) {
        // Over the video the list is a single column, whatever the window does.
        if let Some(layout) = &mut self.side {
            *layout = compact;
            return;
        }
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
    /// "Mover" mode is on (keys reorder the focused favorite).
    pub fn moving(&self) -> bool {
        self.moving.is_some()
    }
    pub fn is_favorite(&self, key: &ChannelKey) -> bool {
        self.favorite_keys.contains(key)
    }
    pub fn favorite_keys(&self) -> &HashSet<ChannelKey> {
        &self.favorite_keys
    }

    /// Channels zapping goes through from the selected group (FR-015), in display order:
    /// favorites and history entries no longer in the playlist are skipped.
    pub fn zap_list(&self) -> Vec<u32> {
        match self.rows() {
            Rows::Range(range) => range.collect(),
            Rows::Entries(entries) => entries.iter().filter_map(|e| e.channel).collect(),
        }
    }

    /// Channels of the playlist group `channel` belongs to.
    pub fn group_channels(&self, channel: u32) -> Vec<u32> {
        self.snapshot
            .channel(channel)
            .and_then(|c| self.snapshot.groups.get(c.group as usize))
            .map(|g| g.channel_range.clone().collect())
            .unwrap_or_default()
    }

    /// The visible channel with that number (FR-016).
    pub fn by_number(&self, number: u32) -> Option<u32> {
        Navigator::new(Arc::clone(&self.snapshot), &self.hidden).by_number(number)
    }

    /// Back from the player (FR-018): focuses `channel` in the selected group if it is there,
    /// otherwise in its playlist group.
    pub fn return_to(&mut self, channel: u32) -> BrowseEffect {
        match self.row_of_channel(channel) {
            Some(row) => {
                self.channel = row;
                self.column = Column::Channels;
                if self.compact {
                    self.showing_channels = true;
                }
                BrowseEffect::Changed
            }
            None => self.reveal(channel),
        }
    }

    /// Per-group hidden flags for the search (FR-027).
    pub fn hidden_mask(&self) -> Vec<bool> {
        Navigator::new(Arc::clone(&self.snapshot), &self.hidden)
            .hidden_mask()
            .to_vec()
    }

    /// The selected group.
    pub fn current_ref(&self) -> Option<GroupRef> {
        self.groups.get(self.group).copied()
    }

    /// Index into `snapshot.groups` of the selected group, if it is a playlist group.
    pub fn current_group_index(&self) -> Option<u32> {
        match self.current_ref()? {
            GroupRef::Playlist(g) => u32::try_from(g).ok(),
            GroupRef::Favorites | GroupRef::Recent => None,
        }
    }

    /// Selects and focuses a channel in its playlist group, e.g. after playing it from the
    /// search. Returns `GroupChanged` when its group was not the selected one.
    pub fn reveal(&mut self, channel: u32) -> BrowseEffect {
        let Some(group) = self.snapshot.channel(channel).map(|c| c.group as usize) else {
            return BrowseEffect::None;
        };
        let Some(position) = self
            .groups
            .iter()
            .position(|&g| g == GroupRef::Playlist(group))
        else {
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

    fn top_bar(&self) -> &'static [TopBarItem] {
        if self.guide { TOP_BAR_GUIDE } else { TOP_BAR }
    }

    /// Shows the "Guide" button, or hides it.
    pub fn set_guide(&mut self, guide: bool) {
        if guide == self.guide {
            return;
        }
        let item = self.top_bar_item();
        self.guide = guide;
        let position = self.top_bar().iter().position(|&i| i == item);
        self.top = position.unwrap_or(self.top.min(self.top_bar().len() - 1));
    }

    pub fn has_guide(&self) -> bool {
        self.guide
    }

    /// The channels of the playlist in a group, as the grid lists them.
    pub fn channels_of(&self, group: GroupRef) -> Vec<u32> {
        match group {
            GroupRef::Favorites => self.favorites.iter().filter_map(|e| e.channel).collect(),
            GroupRef::Recent => self.recent.iter().filter_map(|e| e.channel).collect(),
            GroupRef::Playlist(g) => self
                .snapshot
                .groups
                .get(g)
                .map_or_else(Vec::new, |g| g.channel_range.clone().collect()),
        }
    }

    pub fn top_bar_item(&self) -> TopBarItem {
        self.top_bar()[self.top.min(self.top_bar().len() - 1)]
    }

    /// Groups of the groups column, special groups first.
    pub fn visible_groups(&self) -> &[GroupRef] {
        &self.groups
    }

    /// Number of rows of a group.
    pub fn group_len(&self, group: GroupRef) -> usize {
        match group {
            GroupRef::Favorites => self.favorites.len(),
            GroupRef::Recent => self.recent.len(),
            GroupRef::Playlist(g) => self
                .snapshot
                .groups
                .get(g)
                .map_or(0, |g| g.channel_range.len()),
        }
    }

    /// The selected group, if it is a playlist group.
    pub fn current_group(&self) -> Option<&tolocha_core::model::Group> {
        match self.current_ref()? {
            GroupRef::Playlist(g) => self.snapshot.groups.get(g),
            GroupRef::Favorites | GroupRef::Recent => None,
        }
    }

    /// Rows of the selected group.
    pub fn rows(&self) -> Rows<'_> {
        match self.current_ref() {
            Some(GroupRef::Favorites) => Rows::Entries(&self.favorites),
            Some(GroupRef::Recent) => Rows::Entries(&self.recent),
            Some(GroupRef::Playlist(g)) => Rows::Range(
                self.snapshot
                    .groups
                    .get(g)
                    .map_or(0..0, |g| g.channel_range.clone()),
            ),
            None => Rows::Range(0..0),
        }
    }

    fn channel_count(&self) -> usize {
        match self.rows() {
            Rows::Range(r) => r.len(),
            Rows::Entries(e) => e.len(),
        }
    }

    /// Snapshot index of the focused channel (`None` for a "No disponible" row).
    pub fn focused_channel(&self) -> Option<u32> {
        self.row_target(self.channel).and_then(|t| t.channel)
    }

    /// The focused row.
    pub fn focused_target(&self) -> Option<Target> {
        self.row_target(self.channel)
    }

    /// The row at `row` of the selected group.
    pub fn row_target(&self, row: usize) -> Option<Target> {
        let group = self.current_ref()?;
        match self.rows() {
            Rows::Range(range) => {
                let index = range.start + u32::try_from(row).ok()?;
                if !range.contains(&index) {
                    return None;
                }
                let channel = self.snapshot.channel(index)?;
                Some(Target {
                    key: channel.key.clone(),
                    name: channel.name.clone(),
                    channel: Some(index),
                    group,
                    row,
                })
            }
            Rows::Entries(entries) => entries.get(row).map(|e| Target {
                key: e.key.clone(),
                name: e.name.clone(),
                channel: e.channel,
                group,
                row,
            }),
        }
    }

    pub fn apply(&mut self, action: Action) -> BrowseEffect {
        if self.moving.is_some() {
            return self.apply_moving(action);
        }
        match action {
            Action::MoveFocus(dir) => self.move_focus(dir),
            Action::Activate => self.activate(),
            Action::Back => self.back(),
            Action::OpenSearch => BrowseEffect::OpenSearch,
            Action::OpenPlaylistSwitcher => BrowseEffect::TopBar(TopBarItem::Playlists),
            Action::Settings => BrowseEffect::TopBar(TopBarItem::Settings),
            Action::Guide if self.guide => BrowseEffect::TopBar(TopBarItem::Guide),
            Action::ToggleFavorite => match (self.column, self.focused_target()) {
                (Column::Channels, Some(t)) => BrowseEffect::ToggleFavorite {
                    key: t.key,
                    name: t.name,
                },
                _ => BrowseEffect::None,
            },
            Action::ContextMenu => match (self.column, self.focused_target()) {
                (Column::Channels, Some(t)) => BrowseEffect::ContextMenu(t),
                _ => BrowseEffect::None,
            },
            _ => BrowseEffect::None,
        }
    }

    /// Pointer or touch selection of a group.
    pub fn select_group(&mut self, index: usize) -> BrowseEffect {
        if index >= self.groups.len() || self.moving.is_some() {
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
        if self.moving.is_some() {
            // Clicking a row in "Mover" mode drops the favorite there.
            return self.move_to(index);
        }
        self.channel = index;
        self.play_focused()
    }

    /// Right click or long press on a channel row.
    pub fn context_menu_at(&mut self, index: usize) -> BrowseEffect {
        if self.moving.is_some() {
            return BrowseEffect::None;
        }
        match self.row_target(index) {
            Some(target) => {
                self.column = Column::Channels;
                self.channel = index;
                BrowseEffect::ContextMenu(target)
            }
            None => BrowseEffect::None,
        }
    }

    /// The "Continuar" banner was activated.
    pub fn activate_resume(&mut self) -> BrowseEffect {
        match self.resume.take().and_then(|e| e.channel) {
            Some(channel) => {
                self.column = self.content_column();
                BrowseEffect::Play(channel)
            }
            None => BrowseEffect::None,
        }
    }

    /// Starts "Mover" on the focused favorite.
    pub fn start_move(&mut self) -> BrowseEffect {
        if self.current_ref() != Some(GroupRef::Favorites) || self.favorites.len() < 2 {
            return BrowseEffect::None;
        }
        self.column = Column::Channels;
        self.moving = Some(Moving {
            original: self.favorites.clone(),
        });
        BrowseEffect::Changed
    }

    /// Drag and drop of a favorite with the mouse: `rows` up (negative) or down.
    pub fn drag_favorite(&mut self, from: usize, rows: i32) -> BrowseEffect {
        if self.current_ref() != Some(GroupRef::Favorites) || from >= self.favorites.len() {
            return BrowseEffect::None;
        }
        let last = self.favorites.len() - 1;
        let to = usize::try_from(i64::try_from(from).unwrap_or(0) + i64::from(rows))
            .unwrap_or(0)
            .min(last);
        if to == from {
            return BrowseEffect::None;
        }
        let entry = self.favorites.remove(from);
        self.favorites.insert(to, entry);
        self.channel = to;
        self.column = Column::Channels;
        self.moving = None;
        BrowseEffect::Reordered(self.favorites.iter().map(|e| e.key.clone()).collect())
    }

    fn apply_moving(&mut self, action: Action) -> BrowseEffect {
        match action {
            Action::MoveItem(Direction::Up) | Action::MoveFocus(Direction::Up) => self
                .channel
                .checked_sub(1)
                .map_or(BrowseEffect::None, |to| self.move_to(to)),
            Action::MoveItem(Direction::Down) | Action::MoveFocus(Direction::Down) => {
                self.move_to(self.channel + 1)
            }
            Action::Activate => {
                self.moving = None;
                BrowseEffect::Reordered(self.favorites.iter().map(|e| e.key.clone()).collect())
            }
            Action::Back => {
                if let Some(moving) = self.moving.take() {
                    let key = self.focused_target().map(|t| t.key);
                    self.favorites = moving.original;
                    if let Some(row) =
                        key.and_then(|k| self.favorites.iter().position(|e| e.key == k))
                    {
                        self.channel = row;
                    }
                }
                BrowseEffect::GroupChanged
            }
            _ => BrowseEffect::None,
        }
    }

    fn move_to(&mut self, to: usize) -> BrowseEffect {
        if to >= self.favorites.len() || to == self.channel {
            return BrowseEffect::None;
        }
        let entry = self.favorites.remove(self.channel);
        self.favorites.insert(to, entry);
        self.channel = to;
        BrowseEffect::GroupChanged
    }

    fn play_focused(&mut self) -> BrowseEffect {
        match self.focused_channel() {
            Some(channel) => {
                self.resume = None;
                BrowseEffect::Play(channel)
            }
            None => BrowseEffect::None,
        }
    }

    /// The column below the top bar and the banner.
    fn content_column(&self) -> Column {
        if self.groups.is_empty() {
            Column::TopBar
        } else if !self.compact || self.showing_channels {
            if self.channel_count() > 0 {
                Column::Channels
            } else {
                Column::Groups
            }
        } else {
            Column::Groups
        }
    }

    fn above_content(&mut self) -> BrowseEffect {
        self.column = if self.resume.is_some() {
            Column::Resume
        } else {
            Column::TopBar
        };
        BrowseEffect::Changed
    }

    fn move_focus(&mut self, dir: Direction) -> BrowseEffect {
        match (self.column, dir) {
            (Column::TopBar, Direction::Left | Direction::Previous) => {
                self.top = self.top.saturating_sub(1);
                BrowseEffect::Changed
            }
            (Column::TopBar, Direction::Right | Direction::Next) => {
                self.top = (self.top + 1).min(self.top_bar().len() - 1);
                BrowseEffect::Changed
            }
            (Column::TopBar, Direction::Down) if self.resume.is_some() => {
                self.column = Column::Resume;
                BrowseEffect::Changed
            }
            (Column::TopBar | Column::Resume, Direction::Down) => {
                self.column = self.content_column();
                BrowseEffect::Changed
            }
            (Column::Resume, Direction::Up) => {
                self.column = Column::TopBar;
                BrowseEffect::Changed
            }
            (Column::TopBar | Column::Resume, _) => BrowseEffect::None,
            // Nothing is above the list over the video.
            (Column::Groups, Direction::Up) if self.group == 0 && self.side.is_some() => {
                BrowseEffect::None
            }
            (Column::Groups, Direction::Up) if self.group == 0 => self.above_content(),
            (Column::Groups, Direction::Up) => self.set_group(self.group - 1),
            (Column::Groups, Direction::Down) => {
                self.set_group((self.group + 1).min(self.groups.len().saturating_sub(1)))
            }
            (Column::Groups, Direction::Right | Direction::Next) if !self.compact => {
                self.enter_channels()
            }
            (Column::Channels, Direction::Up) if self.side.is_some() && self.channel == 0 => {
                BrowseEffect::None
            }
            (Column::Channels, Direction::Right | Direction::Next) if self.side.is_some() => {
                BrowseEffect::None
            }
            (Column::Groups, Direction::Right | Direction::Next) if self.side.is_some() => {
                self.activate_group();
                BrowseEffect::Changed
            }
            (Column::Channels, Direction::Left | Direction::Previous) if self.side.is_some() => {
                self.back()
            }
            (Column::Channels, Direction::Up) if self.channel == 0 => self.above_content(),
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
            Column::Resume => self.activate_resume(),
            Column::Groups => {
                self.activate_group();
                BrowseEffect::Changed
            }
            Column::Channels => self.play_focused(),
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
            Column::TopBar | Column::Resume => {
                self.column = self.content_column();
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

    fn set_group(&mut self, index: usize) -> BrowseEffect {
        if index == self.group {
            return BrowseEffect::None;
        }
        self.group = index;
        self.channel = 0;
        BrowseEffect::GroupChanged
    }

    fn clamp_channel(&mut self) {
        self.channel = self.channel.min(self.channel_count().saturating_sub(1));
    }

    fn build_groups(&self) -> Vec<GroupRef> {
        let mut groups = Vec::new();
        if !self.favorites.is_empty() {
            groups.push(GroupRef::Favorites);
        }
        if !self.recent.is_empty() {
            groups.push(GroupRef::Recent);
        }
        groups.extend(
            Navigator::new(Arc::clone(&self.snapshot), &self.hidden)
                .visible_groups()
                .iter()
                .map(|&g| GroupRef::Playlist(g as usize)),
        );
        groups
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
