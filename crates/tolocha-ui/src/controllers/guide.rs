//! The programmes of one channel by days, and the data of one of them (specification 005, US2;
//! contracts/input-actions.md).

use tolocha_core::guide::Programme;

use crate::input::{Action, Direction};

const DAY: i64 = 86_400;
/// Rows a page key jumps.
pub const PAGE: usize = 6;

/// The start of the local day that holds `at`; `offset_at` gives the seconds east of UTC at a
/// moment, so days of 23 and 25 hours come out right.
pub fn day_start(at: i64, offset_at: &dyn Fn(i64) -> i32) -> i64 {
    let offset = i64::from(offset_at(at));
    let midnight = (at + offset).div_euclid(DAY) * DAY;
    // The offset at midnight may not be the one of `at`.
    let guess = midnight - offset;
    midnight - i64::from(offset_at(guess))
}

/// How a day is named over its programmes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayName {
    Yesterday,
    Today,
    Tomorrow,
    /// Named by its date.
    Other,
}

/// A programme of the list, or a stretch without information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub start: i64,
    pub stop: i64,
    pub title: Option<String>,
    /// On now.
    pub current: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleEffect {
    None,
    Changed,
    /// Read the whole programme that starts then, and give it to [`Schedule::show_detail`].
    Detail(i64),
    Close,
}

#[derive(Debug, Clone)]
pub struct Schedule {
    channel: String,
    /// Every programme held, with the gaps between them.
    all: Vec<Item>,
    /// Starts of the days that have something.
    days: Vec<(i64, i64)>,
    today: i64,
    now: i64,
    day: usize,
    focused: usize,
    detail: Option<Programme>,
}

impl Schedule {
    /// `programmes` sorted by start, each with its end.
    pub fn new(
        channel: String,
        programmes: Vec<Programme>,
        now: i64,
        offset_at: &dyn Fn(i64) -> i32,
    ) -> Self {
        let mut all: Vec<Item> = Vec::with_capacity(programmes.len());
        for p in programmes {
            let stop = p.stop.unwrap_or(p.start);
            if let Some(end) = all.last().map(|i| i.stop)
                && p.start > end
            {
                all.push(Item {
                    start: end,
                    stop: p.start,
                    title: None,
                    current: false,
                });
            }
            all.push(Item {
                start: p.start,
                stop,
                current: p.start <= now && now < stop,
                title: Some(p.title),
            });
        }
        let mut days = Vec::new();
        if let (Some(first), Some(last)) = (all.first(), all.last()) {
            let mut start = day_start(first.start, offset_at);
            while start < last.stop {
                // 36 hours on is always within the next day.
                let next = day_start(start + DAY * 3 / 2, offset_at);
                if all.iter().any(|i| i.stop > start && i.start < next) {
                    days.push((start, next));
                }
                start = next;
            }
        }
        let mut schedule = Self {
            channel,
            all,
            days,
            today: day_start(now, offset_at),
            now,
            day: 0,
            focused: 0,
            detail: None,
        };
        schedule.go_to_now();
        schedule
    }

    pub fn channel(&self) -> &str {
        &self.channel
    }

    /// The rows of the day shown.
    pub fn items(&self) -> &[Item] {
        let Some(&(start, next)) = self.days.get(self.day) else {
            return &[];
        };
        let from = self.all.partition_point(|i| i.stop <= start);
        let to = self.all.partition_point(|i| i.start < next);
        &self.all[from..to.max(from)]
    }

    /// The start of the day shown.
    pub fn day(&self) -> i64 {
        self.days.get(self.day).map_or(self.today, |d| d.0)
    }

    pub fn day_name(&self) -> DayName {
        // Days are 23 to 25 hours long: round to the nearest.
        match (self.day() - self.today + DAY / 2).div_euclid(DAY) {
            -1 => DayName::Yesterday,
            0 => DayName::Today,
            1 => DayName::Tomorrow,
            _ => DayName::Other,
        }
    }

    pub fn focused(&self) -> usize {
        self.focused
    }
    pub fn has_previous_day(&self) -> bool {
        self.day > 0
    }
    pub fn has_next_day(&self) -> bool {
        self.day + 1 < self.days.len()
    }
    pub fn detail(&self) -> Option<&Programme> {
        self.detail.as_ref()
    }

    pub fn show_detail(&mut self, programme: Programme) {
        self.detail = Some(programme);
    }

    /// Today, on what is on; else on what comes next.
    fn go_to_now(&mut self) {
        let day = self.days.partition_point(|d| d.1 <= self.now);
        self.day = day.min(self.days.len().saturating_sub(1));
        self.focus_now();
    }

    fn focus_now(&mut self) {
        let items = self.items();
        let at = items.partition_point(|i| i.stop <= self.now);
        self.focused = at.min(items.len().saturating_sub(1));
    }

    fn go_to_day(&mut self, day: usize) -> ScheduleEffect {
        if day >= self.days.len() || day == self.day {
            return ScheduleEffect::None;
        }
        self.day = day;
        if self.day() == self.today {
            self.focus_now();
        } else {
            self.focused = 0;
        }
        ScheduleEffect::Changed
    }

    fn move_to(&mut self, row: usize) -> ScheduleEffect {
        let row = row.min(self.items().len().saturating_sub(1));
        if row == self.focused {
            return ScheduleEffect::None;
        }
        self.focused = row;
        ScheduleEffect::Changed
    }

    /// The data of the focused programme; a gap has none.
    fn ask_detail(&self) -> ScheduleEffect {
        match self.items().get(self.focused) {
            Some(item) if item.title.is_some() => ScheduleEffect::Detail(item.start),
            _ => ScheduleEffect::None,
        }
    }

    /// A row picked with the pointer.
    pub fn choose(&mut self, row: usize) -> ScheduleEffect {
        if row >= self.items().len() {
            return ScheduleEffect::None;
        }
        self.focused = row;
        match self.ask_detail() {
            ScheduleEffect::None => ScheduleEffect::Changed,
            effect => effect,
        }
    }

    pub fn previous_day(&mut self) -> ScheduleEffect {
        match self.day.checked_sub(1) {
            Some(day) => self.go_to_day(day),
            None => ScheduleEffect::None,
        }
    }

    pub fn next_day(&mut self) -> ScheduleEffect {
        self.go_to_day(self.day + 1)
    }

    pub fn apply(&mut self, action: Action) -> ScheduleEffect {
        if self.detail.is_some() {
            return match action {
                Action::Back | Action::Activate | Action::ContextMenu => {
                    self.detail = None;
                    ScheduleEffect::Changed
                }
                _ => ScheduleEffect::None,
            };
        }
        match action {
            Action::MoveFocus(Direction::Left | Direction::Previous) => self.previous_day(),
            Action::MoveFocus(Direction::Right | Direction::Next) => self.next_day(),
            Action::MoveFocus(Direction::Up) => self.move_to(self.focused.saturating_sub(1)),
            Action::MoveFocus(Direction::Down) => self.move_to(self.focused + 1),
            Action::ChannelPrev => self.move_to(self.focused.saturating_sub(PAGE)),
            Action::ChannelNext => self.move_to(self.focused + PAGE),
            Action::Now => {
                self.go_to_now();
                ScheduleEffect::Changed
            }
            Action::Activate | Action::ContextMenu => self.ask_detail(),
            Action::Back => ScheduleEffect::Close,
            _ => ScheduleEffect::None,
        }
    }
}
