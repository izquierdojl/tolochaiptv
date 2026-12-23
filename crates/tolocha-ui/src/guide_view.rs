//! What the screens show of the guide of the shown playlist (specification 005, US1). Like the
//! marks of videos, the rows look it up only when they are drawn.

use std::cell::RefCell;
use std::collections::HashMap;

use chrono::{DateTime, Datelike as _, FixedOffset, Local, Offset as _};
use tolocha_core::guide::matching::{LinkTable, MatchKind};
use tolocha_core::guide::schedule::{NowNext, Slot};
use tolocha_core::redact::SecretUrl;
use tolocha_core::video::looks_like_video;

/// What the information panel shows of a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelGuide {
    pub current: Option<Slot>,
    /// How far the current programme is, 0 to 100.
    pub percent: u8,
    pub next: Option<Slot>,
}

/// Now and next of the channels of one playlist, as read from its guide.
#[derive(Debug, Clone, Default)]
pub struct GuideData {
    links: LinkTable,
    channels: HashMap<u32, NowNext>,
}

fn percent(slot: &Slot, at: i64) -> u8 {
    let length = (slot.stop - slot.start).max(1);
    u8::try_from(((at - slot.start) * 100 / length).clamp(0, 100)).unwrap_or(0)
}

impl GuideData {
    pub fn new(
        links: impl IntoIterator<Item = (MatchKind, String, u32)>,
        channels: impl IntoIterator<Item = (u32, NowNext)>,
    ) -> Self {
        Self {
            links: LinkTable::new(links),
            channels: channels.into_iter().collect(),
        }
    }

    fn channel(&self, tvg_id: Option<&str>, name: &str) -> Option<&NowNext> {
        self.channels.get(&self.links.find(tvg_id, name)?)
    }

    /// Title and progress of what is on at `at`; nothing that has ended.
    pub fn row(&self, tvg_id: Option<&str>, name: &str, at: i64) -> Option<(String, u8)> {
        let (current, _) = self.channel(tvg_id, name)?.at(at);
        current.map(|slot| (slot.title.clone(), percent(slot, at)))
    }

    /// Current and next at `at`, which is in the past when watching behind the live point.
    pub fn panel(&self, tvg_id: Option<&str>, name: &str, at: i64) -> Option<PanelGuide> {
        let (current, next) = self.channel(tvg_id, name)?.at(at);
        if current.is_none() && next.is_none() {
            return None;
        }
        Some(PanelGuide {
            percent: current.map_or(0, |slot| percent(slot, at)),
            current: current.cloned(),
            next: next.cloned(),
        })
    }

    /// Whether something that is shown has ended since it was read.
    pub fn outdated(&self, at: i64) -> bool {
        self.channels.values().any(|n| n.outdated(at))
    }
}

thread_local! {
    static SHOWN: RefCell<(Option<GuideData>, i64)> = const { RefCell::new((None, 0)) };
}

/// The guide of the shown playlist, and the time it is looked at.
pub fn replace(data: Option<GuideData>, at: i64) {
    SHOWN.with(|s| *s.borrow_mut() = (data, at));
}

/// Time goes by.
pub fn set_time(at: i64) {
    SHOWN.with(|s| s.borrow_mut().1 = at);
}

pub fn is_shown() -> bool {
    SHOWN.with(|s| s.borrow().0.is_some())
}

pub fn outdated(at: i64) -> bool {
    SHOWN.with(|s| s.borrow().0.as_ref().is_some_and(|d| d.outdated(at)))
}

/// What a list row shows. Videos have no programme.
pub fn row(url: &SecretUrl, tvg_id: Option<&str>, name: &str) -> Option<(String, u8)> {
    SHOWN.with(|s| {
        let shown = s.borrow();
        let data = shown.0.as_ref()?;
        if looks_like_video(url) {
            return None;
        }
        data.row(tvg_id, name, shown.1)
    })
}

/// What the panel shows, `behind` seconds behind the live point.
pub fn panel(tvg_id: Option<&str>, name: &str, behind: i64) -> Option<PanelGuide> {
    SHOWN.with(|s| {
        let shown = s.borrow();
        shown.0.as_ref()?.panel(tvg_id, name, shown.1 - behind)
    })
}

/// An hour of the day, `offset` seconds east of UTC, as the language writes it (FR-016).
pub fn clock(at: i64, offset: i32, language: &str) -> String {
    let zone = FixedOffset::east_opt(offset);
    let time = DateTime::from_timestamp(at, 0).zip(zone);
    let Some((time, zone)) = time else {
        return String::new();
    };
    let format = if language == "es" {
        "%H:%M"
    } else {
        "%-I:%M %p"
    };
    time.with_timezone(&zone).format(format).to_string()
}

/// Seconds east of UTC of this device at `at`.
pub fn local_offset(at: i64) -> i32 {
    DateTime::from_timestamp(at, 0)
        .map(|t| t.with_timezone(&Local).offset().fix().local_minus_utc())
        .unwrap_or(0)
}

/// [`clock`] in the zone of this device.
pub fn local_clock(at: i64, language: &str) -> String {
    clock(at, local_offset(at), language)
}

/// The weekday (0 is Monday) and the day and month of `at` on this device.
pub fn local_date(at: i64, language: &str) -> (u8, String) {
    let Some(time) = DateTime::from_timestamp(at, 0) else {
        return (0, String::new());
    };
    let time = time.with_timezone(&Local);
    let format = if language == "es" { "%d/%m" } else { "%m/%d" };
    let weekday = u8::try_from(time.weekday().num_days_from_monday()).unwrap_or(0);
    (weekday, time.format(format).to_string())
}

/// The guide channel of a channel of the shown playlist, if it has programmes.
pub fn channel_number(tvg_id: Option<&str>, name: &str) -> Option<u32> {
    SHOWN.with(|s| {
        let data = s.borrow();
        let data = data.0.as_ref()?;
        let number = data.links.find(tvg_id, name)?;
        data.channels.contains_key(&number).then_some(number)
    })
}
