//! Slint models over a shared [`PlaylistSnapshot`]: rows are built on demand for the visible
//! part of the list, never copied (research.md R-03).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use slint::{Model, ModelNotify, ModelTracker, SharedString};
use tolocha_core::monogram;
use tolocha_core::snapshot::PlaylistSnapshot;

use tolocha_core::identity::ChannelKey;

use crate::controllers::browse::{Browse, Entry, GroupRef, Rows};
use crate::guide_view;
use crate::logos;
use crate::{ChannelItem, GroupItem, GroupKind};

/// How far the videos of the shown playlist were seen (specification 004, FR-021). Like the
/// logos, the rows look it up only when they are drawn (research.md R-50).
pub mod marks {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use tolocha_core::identity::ChannelKey;

    use crate::ChannelItem;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Mark {
        /// Left halfway, with the percentage seen.
        Partial(u8),
        Watched,
    }

    thread_local! {
        static MARKS: RefCell<HashMap<ChannelKey, Mark>> = RefCell::default();
    }

    /// The marks of another playlist.
    pub fn replace(marks: impl IntoIterator<Item = (ChannelKey, Mark)>) {
        MARKS.with(|m| *m.borrow_mut() = marks.into_iter().collect());
    }

    pub fn set(key: ChannelKey, mark: Option<Mark>) {
        MARKS.with(|m| {
            let mut m = m.borrow_mut();
            match mark {
                Some(mark) => m.insert(key, mark),
                None => m.remove(&key),
            };
        });
    }

    pub(super) fn fill(item: &mut ChannelItem, key: &ChannelKey) {
        match MARKS.with(|m| m.borrow().get(key).copied()) {
            Some(Mark::Partial(percent)) => item.progress = i32::from(percent),
            Some(Mark::Watched) => item.watched = true,
            None => {}
        }
    }
}

/// Rows waiting for a logo, by its URL, so only they are redrawn when it arrives.
#[derive(Default)]
struct Waiting(RefCell<HashMap<String, Vec<usize>>>);

impl Waiting {
    fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    /// Puts the logo of `channel` into the item of `row`, asking for it if needed.
    fn fill(&self, item: &mut ChannelItem, snapshot: &PlaylistSnapshot, channel: u32, row: usize) {
        let Some(url) = snapshot.channel(channel).and_then(|c| c.logo.as_deref()) else {
            return;
        };
        if let Some(image) = logos::lookup(url) {
            item.logo = image;
            item.has_logo = true;
        } else {
            let mut waiting = self.0.borrow_mut();
            let rows = waiting.entry(url.to_owned()).or_default();
            if !rows.contains(&row) {
                rows.push(row);
            }
        }
    }

    fn arrived(&self, url: &str, notify: &ModelNotify) {
        let rows = self.0.borrow_mut().remove(url);
        for row in rows.into_iter().flatten() {
            notify.row_changed(row);
        }
    }
}

/// Groups column: special groups first, then the visible playlist groups.
pub struct GroupsModel {
    data: RefCell<GroupsData>,
    notify: ModelNotify,
}

struct GroupsData {
    snapshot: Arc<PlaylistSnapshot>,
    groups: Vec<GroupRef>,
    favorites: usize,
    recent: usize,
}

impl GroupsData {
    fn from(browse: &Browse) -> Self {
        Self {
            snapshot: Arc::clone(browse.snapshot()),
            groups: browse.visible_groups().to_vec(),
            favorites: browse.group_len(GroupRef::Favorites),
            recent: browse.group_len(GroupRef::Recent),
        }
    }
}

impl std::fmt::Debug for GroupsModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupsModel").finish_non_exhaustive()
    }
}

impl GroupsModel {
    pub fn new(browse: &Browse) -> Self {
        Self {
            data: RefCell::new(GroupsData::from(browse)),
            notify: ModelNotify::default(),
        }
    }

    pub fn set(&self, browse: &Browse) {
        *self.data.borrow_mut() = GroupsData::from(browse);
        self.notify.reset();
    }
}

impl Model for GroupsModel {
    type Data = GroupItem;

    fn row_count(&self) -> usize {
        self.data.borrow().groups.len()
    }

    fn row_data(&self, row: usize) -> Option<GroupItem> {
        let data = self.data.borrow();
        let count = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
        Some(match *data.groups.get(row)? {
            GroupRef::Favorites => GroupItem {
                name: SharedString::new(),
                count: count(data.favorites),
                ungrouped: false,
                kind: GroupKind::Favorites,
            },
            GroupRef::Recent => GroupItem {
                name: SharedString::new(),
                count: count(data.recent),
                ungrouped: false,
                kind: GroupKind::Recent,
            },
            GroupRef::Playlist(g) => {
                let group = data.snapshot.groups.get(g)?;
                GroupItem {
                    name: SharedString::from(group.name.as_str()),
                    count: count(group.channel_range.len()),
                    ungrouped: group.is_ungrouped(),
                    kind: GroupKind::Playlist,
                }
            }
        })
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

enum OwnedRows {
    Range(Range<u32>),
    Entries(Vec<Entry>),
}

struct ChannelsData {
    snapshot: Arc<PlaylistSnapshot>,
    rows: OwnedRows,
    favorites: HashSet<ChannelKey>,
}

impl ChannelsData {
    fn from(browse: &Browse) -> Self {
        Self {
            snapshot: Arc::clone(browse.snapshot()),
            rows: match browse.rows() {
                Rows::Range(r) => OwnedRows::Range(r),
                Rows::Entries(e) => OwnedRows::Entries(e.to_vec()),
            },
            favorites: browse.favorite_keys().clone(),
        }
    }
}

/// Channels of the selected group: a range of the snapshot, or the rows of a special group.
pub struct ChannelsModel {
    data: RefCell<ChannelsData>,
    notify: ModelNotify,
    waiting: Waiting,
}

impl std::fmt::Debug for ChannelsModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChannelsModel").finish_non_exhaustive()
    }
}

impl ChannelsModel {
    pub fn new(browse: &Browse) -> Self {
        Self {
            data: RefCell::new(ChannelsData::from(browse)),
            notify: ModelNotify::default(),
            waiting: Waiting::default(),
        }
    }

    pub fn set(&self, browse: &Browse) {
        *self.data.borrow_mut() = ChannelsData::from(browse);
        self.waiting.clear();
        self.notify.reset();
    }

    pub fn logo_arrived(&self, url: &str) {
        self.waiting.arrived(url, &self.notify);
    }

    /// Redraws every row: what is on has changed. The list only rebuilds the visible ones.
    pub fn guide_changed(&self) {
        for row in 0..self.row_count() {
            self.notify.row_changed(row);
        }
    }

    /// Redraws the rows of `key`, whose mark changed.
    pub fn mark_changed(&self, key: &ChannelKey) {
        let rows: Vec<usize> = {
            let data = self.data.borrow();
            match &data.rows {
                OwnedRows::Range(range) => rows_of(&data.snapshot, range.clone(), key),
                OwnedRows::Entries(entries) => entries
                    .iter()
                    .enumerate()
                    .filter_map(|(row, e)| (e.key == *key).then_some(row))
                    .collect(),
            }
        };
        for row in rows {
            self.notify.row_changed(row);
        }
    }
}

/// The rows of a list of snapshot indexes that show `key`.
fn rows_of(
    snapshot: &PlaylistSnapshot,
    channels: impl Iterator<Item = u32>,
    key: &ChannelKey,
) -> Vec<usize> {
    channels
        .enumerate()
        .filter_map(|(row, i)| {
            snapshot
                .channel(i)
                .is_some_and(|c| c.key == *key)
                .then_some(row)
        })
        .collect()
}

impl Model for ChannelsModel {
    type Data = ChannelItem;

    fn row_count(&self) -> usize {
        match &self.data.borrow().rows {
            OwnedRows::Range(r) => r.len(),
            OwnedRows::Entries(e) => e.len(),
        }
    }

    fn row_data(&self, row: usize) -> Option<ChannelItem> {
        let data = self.data.borrow();
        match &data.rows {
            OwnedRows::Range(range) => {
                let index = range.start.checked_add(u32::try_from(row).ok()?)?;
                if !range.contains(&index) {
                    return None;
                }
                let mut item = channel_item(&data.snapshot, index)?;
                self.waiting.fill(&mut item, &data.snapshot, index, row);
                if let Some(channel) = data.snapshot.channel(index) {
                    item.favorite = data.favorites.contains(&channel.key);
                    marks::fill(&mut item, &channel.key);
                }
                Some(item)
            }
            OwnedRows::Entries(entries) => {
                let entry = entries.get(row)?;
                let mut item = match entry.channel {
                    Some(index) => {
                        let mut item = channel_item(&data.snapshot, index)?;
                        self.waiting.fill(&mut item, &data.snapshot, index, row);
                        item
                    }
                    None => ChannelItem {
                        name: entry.name.as_str().into(),
                        number: 0,
                        initials: monogram::initials(&entry.name).into(),
                        tone: i32::try_from(monogram::tone(&entry.name)).unwrap_or(0),
                        favorite: false,
                        unavailable: true,
                        ..ChannelItem::default()
                    },
                };
                item.favorite = data.favorites.contains(&entry.key);
                marks::fill(&mut item, &entry.key);
                Some(item)
            }
        }
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

fn channel_item(snapshot: &PlaylistSnapshot, index: u32) -> Option<ChannelItem> {
    let channel = snapshot.channels.get(usize::try_from(index).ok()?)?;
    let (programme, percent) =
        guide_view::row(&channel.url, channel.tvg_id.as_deref(), &channel.name).unwrap_or_default();
    Some(ChannelItem {
        programme: programme.into(),
        programme_percent: i32::from(percent),
        name: SharedString::from(channel.name.as_str()),
        number: i32::try_from(channel.number).unwrap_or(0),
        initials: monogram::initials(&channel.name).into(),
        tone: i32::try_from(monogram::tone(&channel.name)).unwrap_or(0),
        favorite: false,
        unavailable: false,
        ..ChannelItem::default()
    })
}

/// Search results: snapshot indexes in ranking order.
pub struct ResultsModel {
    data: RefCell<(Arc<PlaylistSnapshot>, Vec<u32>)>,
    notify: ModelNotify,
    waiting: Waiting,
}

impl std::fmt::Debug for ResultsModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResultsModel").finish_non_exhaustive()
    }
}

impl ResultsModel {
    pub fn new(snapshot: Arc<PlaylistSnapshot>) -> Self {
        Self {
            data: RefCell::new((snapshot, Vec::new())),
            notify: ModelNotify::default(),
            waiting: Waiting::default(),
        }
    }

    pub fn clear(&self) {
        let mut data = self.data.borrow_mut();
        if !data.1.is_empty() {
            data.1.clear();
            drop(data);
            self.waiting.clear();
            self.notify.reset();
        }
    }

    pub fn set(&self, snapshot: Arc<PlaylistSnapshot>, results: Vec<u32>) {
        *self.data.borrow_mut() = (snapshot, results);
        self.waiting.clear();
        self.notify.reset();
    }

    pub fn logo_arrived(&self, url: &str) {
        self.waiting.arrived(url, &self.notify);
    }

    /// Redraws every row: what is on has changed.
    pub fn guide_changed(&self) {
        for row in 0..self.row_count() {
            self.notify.row_changed(row);
        }
    }

    /// Redraws the rows of `key`, whose mark changed.
    pub fn mark_changed(&self, key: &ChannelKey) {
        let rows = {
            let data = self.data.borrow();
            rows_of(&data.0, data.1.iter().copied(), key)
        };
        for row in rows {
            self.notify.row_changed(row);
        }
    }
}

impl Model for ResultsModel {
    type Data = ChannelItem;

    fn row_count(&self) -> usize {
        self.data.borrow().1.len()
    }

    fn row_data(&self, row: usize) -> Option<ChannelItem> {
        let data = self.data.borrow();
        let index = *data.1.get(row)?;
        let mut item = channel_item(&data.0, index)?;
        self.waiting.fill(&mut item, &data.0, index, row);
        if let Some(channel) = data.0.channel(index) {
            marks::fill(&mut item, &channel.key);
        }
        Some(item)
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}
