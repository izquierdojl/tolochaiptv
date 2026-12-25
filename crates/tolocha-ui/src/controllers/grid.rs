//! The grid of a folder: channels in rows and hours in columns (specification 005, US3;
//! contracts/input-actions.md; research.md R-62). Only the rows and hours on screen, and a
//! margin, are read and built.

use std::collections::HashMap;

use tolocha_core::guide::schedule::Slot;
use tolocha_core::guide::{WINDOW_FUTURE, WINDOW_PAST};

use crate::input::{Action, Direction};

/// The hours across the screen.
pub const SPAN: i64 = 3 * 60 * 60;
/// Columns start on half hours.
const HALF_HOUR: i64 = 30 * 60;

/// What a row needs of a channel.
#[derive(Debug, Clone)]
pub struct ChannelInfo {
    pub number: u32,
    pub name: String,
    /// Its channel in the guide, if it has programmes.
    pub guide: Option<u32>,
}

/// A group of the playlist, as indexes of its channels.
#[derive(Debug, Clone)]
pub struct Folder {
    pub name: String,
    pub channels: Vec<u32>,
}

/// Programmes to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub numbers: Vec<u32>,
    pub from: i64,
    pub to: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    /// Where it starts and how wide it is, as parts of the width of the hours.
    pub x: f32,
    pub width: f32,
    pub start: i64,
    pub stop: i64,
    /// `None`: no information.
    pub title: Option<String>,
    pub on_air: bool,
    pub focused: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub number: u32,
    pub name: String,
    pub cells: Vec<Cell>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridEffect {
    None,
    Changed,
    /// Watch this channel of the playlist.
    Play(u32),
    /// Show the data of a programme.
    Detail {
        number: u32,
        start: i64,
        /// Its channel of the playlist, if it is on now.
        watch: Option<u32>,
    },
    Close,
}

/// A stretch of a row, not yet placed on screen.
struct Span {
    start: i64,
    stop: i64,
    title: Option<String>,
}

pub struct Grid {
    folders: Vec<Folder>,
    folder: usize,
    info: Box<dyn Fn(u32) -> ChannelInfo>,
    /// Row with the focus, and the first one on screen.
    row: usize,
    top: usize,
    rows: usize,
    /// The hour at the left edge.
    start: i64,
    /// The hour the focus is on; only left and right move it.
    hour: i64,
    now: i64,
    header: bool,
    /// Programmes by guide channel, and the hours they cover.
    data: HashMap<u32, Vec<Slot>>,
    held: (i64, i64),
}

impl std::fmt::Debug for Grid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Grid")
            .field("folder", &self.folder)
            .field("row", &self.row)
            .field("hour", &self.hour)
            .finish_non_exhaustive()
    }
}

fn half_hour(at: i64) -> i64 {
    at.div_euclid(HALF_HOUR) * HALF_HOUR
}

impl Grid {
    /// Opens at the present, on `row` of `folder`.
    pub fn new(
        folders: Vec<Folder>,
        folder: usize,
        row: usize,
        now: i64,
        info: Box<dyn Fn(u32) -> ChannelInfo>,
    ) -> Self {
        let folder = folder.min(folders.len().saturating_sub(1));
        let mut grid = Self {
            folders,
            folder,
            info,
            row: 0,
            top: 0,
            rows: 1,
            start: half_hour(now),
            hour: now,
            now,
            header: false,
            data: HashMap::new(),
            held: (0, 0),
        };
        grid.go_to_row(row);
        grid
    }

    pub fn folder(&self) -> &str {
        self.folders
            .get(self.folder)
            .map_or("", |f| f.name.as_str())
    }
    pub fn folder_index(&self) -> usize {
        self.folder
    }
    pub fn has_previous_folder(&self) -> bool {
        self.folder > 0
    }
    pub fn has_next_folder(&self) -> bool {
        self.folder + 1 < self.folders.len()
    }
    pub fn start(&self) -> i64 {
        self.start
    }
    pub fn now(&self) -> i64 {
        self.now
    }
    /// Channels on screen.
    pub fn row_count(&self) -> usize {
        self.rows
    }
    pub fn header_focused(&self) -> bool {
        self.header
    }

    fn channels(&self) -> &[u32] {
        self.folders
            .get(self.folder)
            .map_or(&[], |f| f.channels.as_slice())
    }

    /// How many rows fit on screen.
    pub fn set_rows(&mut self, rows: usize) {
        self.rows = rows.max(1);
        self.follow_row();
    }

    /// Time goes by.
    pub fn set_now(&mut self, now: i64) {
        self.now = now;
    }

    fn follow_row(&mut self) {
        let count = self.channels().len();
        self.top = self
            .top
            .min(self.row)
            .max((self.row + 1).saturating_sub(self.rows));
        self.top = self.top.min(count.saturating_sub(self.rows));
    }

    fn go_to_row(&mut self, row: usize) -> GridEffect {
        let row = row.min(self.channels().len().saturating_sub(1));
        let moved = row != self.row;
        self.row = row;
        self.follow_row();
        if moved {
            GridEffect::Changed
        } else {
            GridEffect::None
        }
    }

    /// The programmes to read for what is on screen and a screen around it.
    pub fn wanted(&self) -> Option<Wanted> {
        let from = self.start - SPAN;
        let to = self.start + 2 * SPAN;
        let covered = self.held.0 <= self.start && self.start + SPAN <= self.held.1;
        let first = self.top.saturating_sub(self.rows);
        let numbers: Vec<u32> = self
            .channels()
            .iter()
            .skip(first)
            .take(self.top - first + 2 * self.rows)
            .filter_map(|&index| (self.info)(index).guide)
            .filter(|n| !covered || !self.data.contains_key(n))
            .collect();
        // Only what is on screen forces a read; the margin goes along with it.
        let missing = self
            .channels()
            .iter()
            .skip(self.top)
            .take(self.rows)
            .filter_map(|&index| (self.info)(index).guide)
            .any(|n| !covered || !self.data.contains_key(&n));
        missing.then_some(Wanted { numbers, from, to })
    }

    /// The answer to [`wanted`](Self::wanted).
    pub fn loaded(&mut self, wanted: &Wanted, programmes: Vec<(u32, Vec<Slot>)>) {
        if self.held != (wanted.from, wanted.to) {
            self.data.clear();
            self.held = (wanted.from, wanted.to);
        }
        for n in &wanted.numbers {
            self.data.entry(*n).or_default();
        }
        self.data.extend(programmes);
    }

    /// Every stretch of a row that touches `[from, to)`, gaps included.
    fn spans(&self, info: &ChannelInfo, from: i64, to: i64) -> Vec<Span> {
        let gap = |start, stop| Span {
            start,
            stop,
            title: None,
        };
        let Some(slots) = info.guide.and_then(|n| self.data.get(&n)) else {
            return vec![gap(from, to)];
        };
        let mut spans = Vec::new();
        let mut at = from;
        for slot in slots.iter().filter(|s| s.stop > from && s.start < to) {
            if slot.start > at {
                spans.push(gap(at, slot.start));
            }
            spans.push(Span {
                start: slot.start,
                stop: slot.stop,
                title: Some(slot.title.clone()),
            });
            at = slot.stop;
        }
        if at < to {
            spans.push(gap(at, to));
        }
        spans
    }

    /// The stretch of the focused row that holds the reference hour.
    fn focused_span(&self) -> Option<Span> {
        let info = (self.info)(*self.channels().get(self.row)?);
        let (from, to) = (self.hour - SPAN, self.hour + SPAN);
        self.spans(&info, from, to)
            .into_iter()
            .find(|s| s.start <= self.hour && self.hour < s.stop)
    }

    /// The rows on screen, their cells cut to the hours shown.
    pub fn visible(&self) -> Vec<Row> {
        let (from, to) = (self.start, self.start + SPAN);
        let part = |seconds: i64| seconds as f32 / SPAN as f32;
        self.channels()
            .iter()
            .enumerate()
            .skip(self.top)
            .take(self.rows)
            .map(|(row, &index)| {
                let info = (self.info)(index);
                let cells = self
                    .spans(&info, from, to)
                    .into_iter()
                    .map(|s| {
                        let left = s.start.max(from);
                        let right = s.stop.min(to);
                        Cell {
                            x: part(left - from),
                            width: part(right - left),
                            start: s.start,
                            stop: s.stop,
                            on_air: s.title.is_some() && s.start <= self.now && self.now < s.stop,
                            focused: !self.header
                                && row == self.row
                                && s.start <= self.hour
                                && self.hour < s.stop,
                            title: s.title,
                        }
                    })
                    .collect();
                Row {
                    number: info.number,
                    name: info.name,
                    cells,
                }
            })
            .collect()
    }

    /// The focused programme with its whole times, for the line above the grid.
    pub fn focused_cell(&self) -> Option<Cell> {
        let span = self.focused_span()?;
        let info = (self.info)(*self.channels().get(self.row)?);
        Some(Cell {
            x: 0.0,
            width: 0.0,
            on_air: info.guide.is_some() && span.start <= self.now && self.now < span.stop,
            focused: true,
            start: span.start,
            stop: span.stop,
            title: span.title,
        })
    }

    /// Keeps the reference hour on screen.
    fn follow_hour(&mut self) {
        if self.hour < self.start {
            self.start = half_hour(self.hour);
        } else if self.hour >= self.start + SPAN - HALF_HOUR {
            self.start = half_hour(self.hour) - SPAN + 2 * HALF_HOUR;
        }
    }

    fn first_hour(&self) -> i64 {
        self.now - WINDOW_PAST
    }
    fn last_hour(&self) -> i64 {
        self.now + WINDOW_FUTURE - 1
    }

    /// To the programme before or after the focused one.
    fn move_hour(&mut self, forward: bool) -> GridEffect {
        let Some(span) = self.focused_span() else {
            return GridEffect::None;
        };
        let guided = self
            .channels()
            .get(self.row)
            .is_some_and(|&i| (self.info)(i).guide.is_some());
        // A row without guide is one cell: the hour moves half an hour at a time.
        let hour = match (guided, forward) {
            (true, true) => span.stop,
            (true, false) => span.start - 1,
            (false, true) => half_hour(self.hour) + HALF_HOUR,
            (false, false) => half_hour(self.hour) - HALF_HOUR,
        };
        let hour = hour.clamp(self.first_hour(), self.last_hour());
        if hour == self.hour {
            return GridEffect::None;
        }
        self.hour = hour;
        // To the start of the programme, so that it is seen from there.
        if !forward && let Some(before) = self.focused_span() {
            self.hour = before.start.max(self.first_hour());
        }
        self.follow_hour();
        GridEffect::Changed
    }

    fn go_to_now(&mut self) -> GridEffect {
        self.hour = self.now;
        self.start = half_hour(self.now);
        self.header = false;
        GridEffect::Changed
    }

    fn change_folder(&mut self, forward: bool) -> GridEffect {
        let next = if forward {
            Some(self.folder + 1).filter(|&f| f < self.folders.len())
        } else {
            self.folder.checked_sub(1)
        };
        let Some(folder) = next else {
            return GridEffect::None;
        };
        self.folder = folder;
        self.row = 0;
        self.top = 0;
        GridEffect::Changed
    }

    /// The data of the focused programme.
    fn detail(&self) -> GridEffect {
        let Some(&index) = self.channels().get(self.row) else {
            return GridEffect::None;
        };
        match ((self.info)(index).guide, self.focused_span()) {
            (Some(number), Some(span)) if span.title.is_some() => GridEffect::Detail {
                number,
                start: span.start,
                watch: (span.start <= self.now && self.now < span.stop).then_some(index),
            },
            _ => GridEffect::None,
        }
    }

    /// "OK": the data of the programme, from where a channel can be watched if it is on now. With
    /// nothing to say of the present, the channel is watched at once.
    fn activate(&self) -> GridEffect {
        let Some(&index) = self.channels().get(self.row) else {
            return GridEffect::None;
        };
        // Still being read: it is not known yet whether there is something to say.
        if (self.info)(index)
            .guide
            .is_some_and(|n| !self.data.contains_key(&n))
        {
            return GridEffect::None;
        }
        match self.focused_span() {
            Some(span)
                if span.title.is_none() && span.start <= self.now && self.now < span.stop =>
            {
                GridEffect::Play(index)
            }
            _ => self.detail(),
        }
    }

    /// A cell picked with the pointer: row on screen and cell in it.
    pub fn choose(&mut self, row: usize, cell: usize) -> GridEffect {
        if !self.point_at(row, cell) {
            return GridEffect::None;
        }
        match self.activate() {
            GridEffect::None => GridEffect::Changed,
            effect => effect,
        }
    }

    /// The data of a cell, by right click or a long press.
    pub fn choose_data(&mut self, row: usize, cell: usize) -> GridEffect {
        if !self.point_at(row, cell) {
            return GridEffect::None;
        }
        match self.detail() {
            GridEffect::None => GridEffect::Changed,
            effect => effect,
        }
    }

    fn point_at(&mut self, row: usize, cell: usize) -> bool {
        let visible = self.visible();
        let Some(picked) = visible.get(row).and_then(|r| r.cells.get(cell)) else {
            return false;
        };
        self.header = false;
        self.row = self.top + row;
        // The present if the cell is on now, else where it is first seen.
        self.hour = if picked.start <= self.now && self.now < picked.stop {
            self.now
        } else {
            picked.start.max(self.start)
        };
        true
    }

    /// Wheel or drag over the channels.
    pub fn scroll_rows(&mut self, rows: i32) -> GridEffect {
        let max = self.channels().len().saturating_sub(self.rows);
        let top = self
            .top
            .saturating_add_signed(isize::try_from(rows).unwrap_or(0))
            .min(max);
        if top == self.top {
            return GridEffect::None;
        }
        self.top = top;
        // The focus stays on screen.
        self.row = self.row.clamp(top, top + self.rows - 1);
        GridEffect::Changed
    }

    /// Wheel or drag over the hours, in half hours.
    pub fn scroll_hours(&mut self, steps: i32) -> GridEffect {
        let start = (self.start + i64::from(steps) * HALF_HOUR).clamp(
            half_hour(self.first_hour()),
            half_hour(self.last_hour()) - SPAN + HALF_HOUR,
        );
        if start == self.start {
            return GridEffect::None;
        }
        self.start = start;
        self.hour = self.hour.clamp(start, start + SPAN - 1);
        GridEffect::Changed
    }

    pub fn previous_folder(&mut self) -> GridEffect {
        self.change_folder(false)
    }
    pub fn next_folder(&mut self) -> GridEffect {
        self.change_folder(true)
    }

    pub fn apply(&mut self, action: Action) -> GridEffect {
        use Direction as D;
        match action {
            Action::Back | Action::Guide => GridEffect::Close,
            Action::Now => self.go_to_now(),
            Action::MoveFocus(dir) if self.header => match dir {
                D::Left | D::Previous => self.change_folder(false),
                D::Right | D::Next => self.change_folder(true),
                D::Down => {
                    self.header = false;
                    GridEffect::Changed
                }
                D::Up => GridEffect::None,
            },
            _ if self.header => GridEffect::None,
            Action::MoveFocus(D::Up) if self.row == 0 => {
                self.header = true;
                GridEffect::Changed
            }
            Action::MoveFocus(D::Up) => self.go_to_row(self.row - 1),
            Action::MoveFocus(D::Down) => self.go_to_row(self.row + 1),
            Action::MoveFocus(D::Left | D::Previous) => self.move_hour(false),
            Action::MoveFocus(D::Right | D::Next) => self.move_hour(true),
            Action::ChannelPrev => self.go_to_row(self.row.saturating_sub(self.rows)),
            Action::ChannelNext => self.go_to_row(self.row + self.rows),
            Action::Activate => self.activate(),
            Action::ContextMenu | Action::ToggleInfo => self.detail(),
            _ => GridEffect::None,
        }
    }
}
