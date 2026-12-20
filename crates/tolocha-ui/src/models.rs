//! Slint models over a shared [`PlaylistSnapshot`]: rows are built on demand for the visible
//! part of the list, never copied (research.md R-03).

use std::cell::RefCell;
use std::ops::Range;
use std::sync::Arc;

use slint::{Model, ModelNotify, ModelTracker, SharedString};
use tolocha_core::monogram;
use tolocha_core::snapshot::PlaylistSnapshot;

use crate::{ChannelItem, GroupItem};

/// Visible groups of a snapshot.
pub struct GroupsModel {
    data: RefCell<(Arc<PlaylistSnapshot>, Vec<usize>)>,
    notify: ModelNotify,
}

impl std::fmt::Debug for GroupsModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupsModel").finish_non_exhaustive()
    }
}

impl GroupsModel {
    pub fn new(snapshot: Arc<PlaylistSnapshot>, visible: Vec<usize>) -> Self {
        Self {
            data: RefCell::new((snapshot, visible)),
            notify: ModelNotify::default(),
        }
    }

    pub fn set(&self, snapshot: Arc<PlaylistSnapshot>, visible: Vec<usize>) {
        *self.data.borrow_mut() = (snapshot, visible);
        self.notify.reset();
    }
}

impl Model for GroupsModel {
    type Data = GroupItem;

    fn row_count(&self) -> usize {
        self.data.borrow().1.len()
    }

    fn row_data(&self, row: usize) -> Option<GroupItem> {
        let data = self.data.borrow();
        let group = data.0.groups.get(*data.1.get(row)?)?;
        Some(GroupItem {
            name: SharedString::from(group.name.as_str()),
            count: i32::try_from(group.channel_range.len()).unwrap_or(i32::MAX),
            ungrouped: group.is_ungrouped(),
        })
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

/// Channels of one group: a range of the snapshot's channels.
pub struct ChannelsModel {
    data: RefCell<(Arc<PlaylistSnapshot>, Range<u32>)>,
    notify: ModelNotify,
}

impl std::fmt::Debug for ChannelsModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChannelsModel").finish_non_exhaustive()
    }
}

impl ChannelsModel {
    pub fn new(snapshot: Arc<PlaylistSnapshot>, range: Range<u32>) -> Self {
        Self {
            data: RefCell::new((snapshot, range)),
            notify: ModelNotify::default(),
        }
    }

    pub fn set(&self, snapshot: Arc<PlaylistSnapshot>, range: Range<u32>) {
        *self.data.borrow_mut() = (snapshot, range);
        self.notify.reset();
    }
}

impl Model for ChannelsModel {
    type Data = ChannelItem;

    fn row_count(&self) -> usize {
        self.data.borrow().1.len()
    }

    fn row_data(&self, row: usize) -> Option<ChannelItem> {
        let data = self.data.borrow();
        let index = data.1.start.checked_add(u32::try_from(row).ok()?)?;
        if !data.1.contains(&index) {
            return None;
        }
        channel_item(&data.0, index)
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

fn channel_item(snapshot: &PlaylistSnapshot, index: u32) -> Option<ChannelItem> {
    let channel = snapshot.channels.get(usize::try_from(index).ok()?)?;
    Some(ChannelItem {
        name: SharedString::from(channel.name.as_str()),
        number: i32::try_from(channel.number).unwrap_or(0),
        initials: monogram::initials(&channel.name).into(),
        tone: i32::try_from(monogram::tone(&channel.name)).unwrap_or(0),
    })
}

/// Search results: snapshot indexes in ranking order.
pub struct ResultsModel {
    data: RefCell<(Arc<PlaylistSnapshot>, Vec<u32>)>,
    notify: ModelNotify,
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
        }
    }

    pub fn clear(&self) {
        let mut data = self.data.borrow_mut();
        if !data.1.is_empty() {
            data.1.clear();
            drop(data);
            self.notify.reset();
        }
    }

    pub fn set(&self, snapshot: Arc<PlaylistSnapshot>, results: Vec<u32>) {
        *self.data.borrow_mut() = (snapshot, results);
        self.notify.reset();
    }
}

impl Model for ResultsModel {
    type Data = ChannelItem;

    fn row_count(&self) -> usize {
        self.data.borrow().1.len()
    }

    fn row_data(&self, row: usize) -> Option<ChannelItem> {
        let data = self.data.borrow();
        channel_item(&data.0, *data.1.get(row)?)
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}
