//! Playlist switcher and manager (FR-006, FR-007, FR-009): pick the active playlist, add one,
//! and for each playlist edit, refresh now, change the refresh policy or delete it.

use tolocha_core::guide::{GuideError, GuideOutcome};
use tolocha_core::model::{GuideMode, PlaylistId, RefreshPolicy};
use tolocha_core::ports::StoredPlaylist;

use crate::input::{Action, Direction};

/// Buttons of a playlist row, left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowAction {
    Edit,
    Refresh,
    Policy,
    Delete,
}

pub const ROW_ACTIONS: [RowAction; 4] = [
    RowAction::Edit,
    RowAction::Refresh,
    RowAction::Policy,
    RowAction::Delete,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowStatus {
    Ok,
    Updating,
    /// The last attempt failed; the saved copy is shown.
    Failed,
}

/// What the manager says about the guide of a playlist (FR-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GuideStatus {
    /// Nothing to say: off, not declared or not decided.
    #[default]
    None,
    /// Turned on and not downloaded yet.
    Pending,
    Loading,
    Ok,
    Failed(GuideError),
    /// A playlist from before the guide existed that never updates.
    UpdateToFind,
}

pub fn guide_status(row: &StoredPlaylist, loading: bool) -> GuideStatus {
    let guide = &row.guide;
    match guide.mode {
        _ if loading => GuideStatus::Loading,
        GuideMode::Off => GuideStatus::None,
        GuideMode::Ask if guide.declared.is_none() && row.refresh == RefreshPolicy::Never => {
            GuideStatus::UpdateToFind
        }
        GuideMode::Ask => GuideStatus::None,
        GuideMode::Auto if guide.declared.is_none() => GuideStatus::None,
        GuideMode::Auto | GuideMode::Custom => match guide.outcome {
            None => GuideStatus::Pending,
            Some(GuideOutcome::Ok(_)) => GuideStatus::Ok,
            Some(GuideOutcome::Failed(error)) => GuideStatus::Failed(error),
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistRow {
    pub id: PlaylistId,
    pub name: String,
    pub active: bool,
    pub status: RowStatus,
    pub refresh: RefreshPolicy,
    /// Minutes since the last successful load.
    pub updated_minutes_ago: Option<u64>,
    pub guide: GuideStatus,
    /// The device a received list comes from; empty for one of this device.
    pub copy_of: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistsFocus {
    /// The "Añadir lista" button above the list.
    Add,
    Row {
        row: usize,
        /// `None`: the row itself (activating it switches playlist).
        action: Option<usize>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistsEffect {
    None,
    Changed,
    Activate(PlaylistId),
    Add,
    Edit(PlaylistId),
    RefreshNow(PlaylistId),
    SetRefresh(PlaylistId, RefreshPolicy),
    /// Ask for confirmation, then delete.
    Delete(PlaylistId),
    Close,
}

#[derive(Debug, Clone)]
pub struct PlaylistsView {
    rows: Vec<PlaylistRow>,
    focused: PlaylistsFocus,
}

impl PlaylistsView {
    /// Opens with the active playlist focused.
    pub fn new(rows: Vec<PlaylistRow>) -> Self {
        let focused = rows
            .iter()
            .position(|r| r.active)
            .or((!rows.is_empty()).then_some(0))
            .map_or(PlaylistsFocus::Add, |row| PlaylistsFocus::Row {
                row,
                action: None,
            });
        Self { rows, focused }
    }

    pub fn rows(&self) -> &[PlaylistRow] {
        &self.rows
    }
    pub fn focused(&self) -> PlaylistsFocus {
        self.focused
    }

    /// New data (a refresh finished, a playlist was renamed or deleted); keeps the focus on the
    /// same playlist when it still exists.
    pub fn set_rows(&mut self, rows: Vec<PlaylistRow>) {
        let focused_id = match self.focused {
            PlaylistsFocus::Row { row, .. } => self.rows.get(row).map(|r| r.id),
            PlaylistsFocus::Add => None,
        };
        let action = match self.focused {
            PlaylistsFocus::Row { action, .. } => action,
            PlaylistsFocus::Add => None,
        };
        self.rows = rows;
        self.focused = match (self.focused, focused_id) {
            (PlaylistsFocus::Add, _) => PlaylistsFocus::Add,
            (_, Some(id)) if let Some(row) = self.rows.iter().position(|r| r.id == id) => {
                PlaylistsFocus::Row { row, action }
            }
            (PlaylistsFocus::Row { row, .. }, _) if !self.rows.is_empty() => PlaylistsFocus::Row {
                row: row.min(self.rows.len() - 1),
                action: None,
            },
            _ => PlaylistsFocus::Add,
        };
    }

    /// Pointer: the "add playlist" button was clicked.
    pub fn select_add(&mut self) -> PlaylistsEffect {
        self.focused = PlaylistsFocus::Add;
        self.activate()
    }

    /// Pointer: a row was clicked.
    pub fn select_row(&mut self, row: usize) -> PlaylistsEffect {
        match self.rows.get(row) {
            Some(r) => {
                self.focused = PlaylistsFocus::Row { row, action: None };
                PlaylistsEffect::Activate(r.id)
            }
            None => PlaylistsEffect::None,
        }
    }

    /// Pointer: a row button was clicked.
    pub fn select_action(&mut self, row: usize, action: usize) -> PlaylistsEffect {
        if row >= self.rows.len() || action >= ROW_ACTIONS.len() {
            return PlaylistsEffect::None;
        }
        self.focused = PlaylistsFocus::Row {
            row,
            action: Some(action),
        };
        self.activate()
    }

    pub fn apply(&mut self, action: Action) -> PlaylistsEffect {
        match action {
            Action::MoveFocus(dir) => self.move_focus(dir),
            Action::Activate => self.activate(),
            Action::Back | Action::OpenPlaylistSwitcher => PlaylistsEffect::Close,
            _ => PlaylistsEffect::None,
        }
    }

    fn activate(&mut self) -> PlaylistsEffect {
        match self.focused {
            PlaylistsFocus::Add => PlaylistsEffect::Add,
            PlaylistsFocus::Row { row, action } => {
                let Some(r) = self.rows.get(row) else {
                    return PlaylistsEffect::None;
                };
                match action.and_then(|a| ROW_ACTIONS.get(a)) {
                    None => PlaylistsEffect::Activate(r.id),
                    Some(RowAction::Edit) => PlaylistsEffect::Edit(r.id),
                    Some(RowAction::Refresh) => PlaylistsEffect::RefreshNow(r.id),
                    Some(RowAction::Policy) => {
                        PlaylistsEffect::SetRefresh(r.id, next_policy(r.refresh))
                    }
                    Some(RowAction::Delete) => PlaylistsEffect::Delete(r.id),
                }
            }
        }
    }

    fn move_focus(&mut self, dir: Direction) -> PlaylistsEffect {
        use PlaylistsFocus as F;
        let last_action = ROW_ACTIONS.len() - 1;
        let next = match (self.focused, dir) {
            (F::Add, Direction::Down | Direction::Next) if !self.rows.is_empty() => F::Row {
                row: 0,
                action: None,
            },
            (F::Row { row: 0, .. }, Direction::Up) => F::Add,
            (F::Row { row, .. }, Direction::Up) => F::Row {
                row: row - 1,
                action: None,
            },
            (F::Row { row, .. }, Direction::Down) if row + 1 < self.rows.len() => F::Row {
                row: row + 1,
                action: None,
            },
            (F::Row { row, action: None }, Direction::Right | Direction::Next) => F::Row {
                row,
                action: Some(0),
            },
            (
                F::Row {
                    row,
                    action: Some(a),
                },
                Direction::Right | Direction::Next,
            ) if a < last_action => F::Row {
                row,
                action: Some(a + 1),
            },
            (
                F::Row {
                    row,
                    action: Some(0),
                },
                Direction::Left | Direction::Previous,
            ) => F::Row { row, action: None },
            (
                F::Row {
                    row,
                    action: Some(a),
                },
                Direction::Left | Direction::Previous,
            ) => F::Row {
                row,
                action: Some(a - 1),
            },
            _ => return PlaylistsEffect::None,
        };
        self.focused = next;
        PlaylistsEffect::Changed
    }
}

/// "Al arrancar" → "Diaria" → "Nunca" → "Al arrancar".
pub fn next_policy(policy: RefreshPolicy) -> RefreshPolicy {
    match policy {
        RefreshPolicy::OnStartup => RefreshPolicy::Daily,
        RefreshPolicy::Daily => RefreshPolicy::Never,
        RefreshPolicy::Never => RefreshPolicy::OnStartup,
    }
}
