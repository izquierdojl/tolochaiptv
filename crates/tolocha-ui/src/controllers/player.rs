//! Full-screen player (FR-014…FR-020, FR-022a): zapping within the current group, jumping by
//! number, the overlay panel and the error panel. Playback itself is driven by
//! `tolocha_core::playback::Session` in the app; this controller only decides what the user asked.

use std::time::Duration;

use tolocha_core::playback::{FailReason, PlaybackState};

use crate::input::{Action, Direction};

/// The overlay hides after this long without interaction (FR-017).
pub const OVERLAY_TIMEOUT: Duration = Duration::from_secs(4);
/// Typed digits are committed after this pause (FR-016).
pub const DIGIT_TIMEOUT: Duration = Duration::from_millis(1500);
/// Longest channel number that can be typed.
pub const MAX_DIGITS: usize = 5;

/// What the player shows about the stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Loading,
    Playing,
    Reconnecting { attempt: u8 },
    Failed(FailReason),
}

impl Status {
    pub fn from_session(state: &PlaybackState) -> Option<Self> {
        Some(match state {
            PlaybackState::Stopped => return None,
            PlaybackState::Opening { .. } => Self::Loading,
            PlaybackState::Playing { .. } => Self::Playing,
            PlaybackState::Reconnecting { attempt, .. } => Self::Reconnecting { attempt: *attempt },
            PlaybackState::Failed { reason, .. } => Self::Failed(*reason),
        })
    }
}

/// Buttons of the overlay panel, so zapping, favorites and numbers work with a pointer or a
/// D-pad alone (SC-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayButton {
    Back,
    Previous,
    Favorite,
    Keypad,
    Next,
}

/// Overlay buttons in display order.
pub const OVERLAY_BUTTONS: [OverlayButton; 5] = [
    OverlayButton::Back,
    OverlayButton::Previous,
    OverlayButton::Favorite,
    OverlayButton::Keypad,
    OverlayButton::Next,
];

/// The on-screen keypad, three columns: 1-9, then erase, 0 and OK.
pub const KEYPAD_COLUMNS: usize = 3;
pub const KEYPAD_ERASE: usize = 9;
pub const KEYPAD_ZERO: usize = 10;
pub const KEYPAD_OK: usize = 11;

/// Buttons of the error panel (FR-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorButton {
    Retry,
    Next,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerEffect {
    None,
    /// Something on screen changed.
    Changed,
    /// Play this channel (snapshot index); the overlay was shown.
    Play(u32),
    Retry,
    /// The overlay was shown or touched: (re)start its hide timer.
    OverlayShown,
    /// A digit was typed: (re)start the commit timer.
    DigitTyped,
    /// Look the typed number up and call [`Player::jump`] or [`Player::not_found`].
    CommitNumber(u32),
    ToggleFavorite(u32),
    ToggleFullscreen,
    /// Back to the list with this channel focused (FR-018).
    Back(u32),
}

#[derive(Debug, Clone)]
pub struct Player {
    /// The channels of the group zapping moves through (FR-015), in display order.
    zap: Vec<u32>,
    position: usize,
    status: Status,
    overlay: bool,
    digits: String,
    /// The typed number matched no channel.
    not_found: Option<u32>,
    error_focus: ErrorButton,
    /// Focused overlay button, if the user moved to one.
    control: Option<usize>,
    /// Focused key of the on-screen keypad while it is open.
    keypad: Option<usize>,
}

impl Player {
    /// Starts playing `channel`, zapping through `zap` (which should contain it).
    pub fn new(zap: Vec<u32>, channel: u32) -> Self {
        let mut player = Self {
            zap: Vec::new(),
            position: 0,
            status: Status::Loading,
            overlay: true,
            digits: String::new(),
            not_found: None,
            error_focus: ErrorButton::Retry,
            control: None,
            keypad: None,
        };
        player.set_zap(zap, channel);
        player
    }

    fn set_zap(&mut self, mut zap: Vec<u32>, channel: u32) {
        self.position = match zap.iter().position(|&c| c == channel) {
            Some(position) => position,
            None => {
                zap = vec![channel];
                0
            }
        };
        self.zap = zap;
    }

    pub fn channel(&self) -> u32 {
        self.zap.get(self.position).copied().unwrap_or(0)
    }
    pub fn status(&self) -> Status {
        self.status
    }
    pub fn overlay(&self) -> bool {
        self.overlay
    }
    pub fn digits(&self) -> &str {
        &self.digits
    }
    pub fn not_found(&self) -> Option<u32> {
        self.not_found
    }
    pub fn error_focus(&self) -> Option<ErrorButton> {
        matches!(self.status, Status::Failed(_)).then_some(self.error_focus)
    }
    pub fn control(&self) -> Option<usize> {
        self.control
    }
    pub fn keypad(&self) -> Option<usize> {
        self.keypad
    }
    /// An unsupported format cannot be retried, only skipped (FR-022a).
    pub fn can_retry(&self) -> bool {
        self.status != Status::Failed(FailReason::UnsupportedFormat)
    }
    /// The error panel takes the arrow keys (left/right between its buttons).
    pub fn error_shown(&self) -> bool {
        matches!(self.status, Status::Failed(_))
    }

    /// The session state changed.
    pub fn set_status(&mut self, status: Status) -> PlayerEffect {
        if status == self.status {
            return PlayerEffect::None;
        }
        if matches!(status, Status::Failed(_)) && !self.error_shown() {
            self.error_focus = if status == Status::Failed(FailReason::UnsupportedFormat) {
                ErrorButton::Next
            } else {
                ErrorButton::Retry
            };
        }
        self.status = status;
        PlayerEffect::Changed
    }

    pub fn apply(&mut self, action: Action) -> PlayerEffect {
        if let Some(focused) = self.keypad
            && let Some(effect) = self.apply_keypad(focused, action)
        {
            return effect;
        }
        match action {
            Action::ChannelPrev | Action::MoveFocus(Direction::Up) => self.step(-1),
            Action::ChannelNext | Action::MoveFocus(Direction::Down) => self.step(1),
            Action::MoveFocus(
                Direction::Left | Direction::Right | Direction::Next | Direction::Previous,
            ) if self.error_shown() && self.can_retry() => {
                self.error_focus = match self.error_focus {
                    ErrorButton::Retry => ErrorButton::Next,
                    ErrorButton::Next => ErrorButton::Retry,
                };
                PlayerEffect::Changed
            }
            Action::Activate if self.error_shown() => match self.error_focus {
                ErrorButton::Retry => PlayerEffect::Retry,
                ErrorButton::Next => self.step(1),
            },
            Action::Activate if !self.digits.is_empty() => self.commit_digits(),
            Action::MoveFocus(Direction::Left) if !self.error_shown() => self.move_control(-1),
            Action::MoveFocus(Direction::Right) if !self.error_shown() => self.move_control(1),
            Action::ShowOverlay | Action::Activate => match self.control {
                Some(index) if self.overlay => self.press_control(index),
                _ => self.show_overlay(),
            },
            Action::DigitInput(digit) => self.type_digit(digit),
            Action::ToggleFavorite => PlayerEffect::ToggleFavorite(self.channel()),
            Action::ToggleFullscreen => PlayerEffect::ToggleFullscreen,
            Action::Back if !self.digits.is_empty() => {
                self.digits.clear();
                PlayerEffect::Changed
            }
            Action::Back => PlayerEffect::Back(self.channel()),
            _ => PlayerEffect::None,
        }
    }

    /// Moves the focus along the overlay buttons; the first press only shows them.
    fn move_control(&mut self, step: i32) -> PlayerEffect {
        let last = OVERLAY_BUTTONS.len() - 1;
        self.control = Some(match self.control {
            Some(index) if self.overlay => {
                if step < 0 {
                    index.saturating_sub(1)
                } else {
                    (index + 1).min(last)
                }
            }
            _ if step < 0 => 1,
            _ => last,
        });
        self.show_overlay()
    }

    /// An overlay button was clicked or activated.
    pub fn press_control(&mut self, index: usize) -> PlayerEffect {
        match OVERLAY_BUTTONS.get(index) {
            Some(OverlayButton::Back) => PlayerEffect::Back(self.channel()),
            Some(OverlayButton::Previous) => self.step(-1),
            Some(OverlayButton::Next) => self.step(1),
            Some(OverlayButton::Favorite) => PlayerEffect::ToggleFavorite(self.channel()),
            Some(OverlayButton::Keypad) => {
                self.keypad = Some(0);
                self.digits.clear();
                self.not_found = None;
                self.overlay = true;
                PlayerEffect::Changed
            }
            None => PlayerEffect::None,
        }
    }

    /// Actions while the keypad is open; `None` lets them act on the player as usual.
    fn apply_keypad(&mut self, focused: usize, action: Action) -> Option<PlayerEffect> {
        let (row, column) = (focused / KEYPAD_COLUMNS, focused % KEYPAD_COLUMNS);
        let to = |row: usize, column: usize| row * KEYPAD_COLUMNS + column;
        let moved = match action {
            Action::MoveFocus(Direction::Up) => to(row.saturating_sub(1), column),
            Action::MoveFocus(Direction::Down) => to((row + 1).min(3), column),
            Action::MoveFocus(Direction::Left) => to(row, column.saturating_sub(1)),
            Action::MoveFocus(Direction::Right) => to(row, (column + 1).min(2)),
            Action::MoveFocus(Direction::Next) => (focused + 1).min(KEYPAD_OK),
            Action::MoveFocus(Direction::Previous) => focused.saturating_sub(1),
            Action::Activate => return Some(self.press_key(focused)),
            Action::DigitInput(digit) => {
                self.type_digit(digit);
                return Some(PlayerEffect::Changed);
            }
            Action::Back => {
                self.keypad = None;
                self.digits.clear();
                return Some(PlayerEffect::OverlayShown);
            }
            _ => {
                self.keypad = None;
                return None;
            }
        };
        self.keypad = Some(moved);
        Some(PlayerEffect::Changed)
    }

    /// A keypad key was clicked or activated. Nothing is committed by time: the user presses
    /// OK, as moving with a D-pad is slow.
    pub fn press_key(&mut self, key: usize) -> PlayerEffect {
        if self.keypad.is_none() {
            return PlayerEffect::None;
        }
        self.keypad = Some(key.min(KEYPAD_OK));
        match key {
            KEYPAD_ERASE => {
                self.digits.pop();
            }
            KEYPAD_OK => {
                self.keypad = None;
                return self.commit_digits();
            }
            _ => {
                let digit = if key == KEYPAD_ZERO { 0 } else { key + 1 };
                if let Ok(digit) = u8::try_from(digit) {
                    self.type_digit(digit);
                }
            }
        }
        PlayerEffect::Changed
    }

    /// Previous (-1) or next (+1) channel of the group, wrapping (FR-015).
    pub fn step(&mut self, step: i32) -> PlayerEffect {
        let len = self.zap.len();
        if len == 0 {
            return PlayerEffect::None;
        }
        let len_i = i64::try_from(len).unwrap_or(i64::MAX);
        let position = i64::try_from(self.position).unwrap_or(0);
        self.position =
            usize::try_from((position + i64::from(step)).rem_euclid(len_i)).unwrap_or(0);
        self.started()
    }

    fn started(&mut self) -> PlayerEffect {
        self.status = Status::Loading;
        self.overlay = true;
        self.digits.clear();
        self.not_found = None;
        self.keypad = None;
        PlayerEffect::Play(self.channel())
    }

    pub fn show_overlay(&mut self) -> PlayerEffect {
        self.overlay = true;
        PlayerEffect::OverlayShown
    }

    /// The overlay timer fired.
    pub fn hide_overlay(&mut self) -> PlayerEffect {
        // The keypad stays until the user confirms or closes it.
        if !self.overlay || self.keypad.is_some() {
            return PlayerEffect::None;
        }
        self.overlay = false;
        self.control = None;
        self.not_found = None;
        PlayerEffect::Changed
    }

    pub fn toggle_overlay(&mut self) -> PlayerEffect {
        if self.overlay {
            self.hide_overlay()
        } else {
            self.show_overlay()
        }
    }

    fn type_digit(&mut self, digit: u8) -> PlayerEffect {
        if digit > 9 || self.digits.len() >= MAX_DIGITS {
            return PlayerEffect::None;
        }
        self.digits.push(char::from(b'0' + digit));
        self.not_found = None;
        self.overlay = true;
        PlayerEffect::DigitTyped
    }

    /// The digit timer fired, or the user confirmed the number.
    pub fn commit_digits(&mut self) -> PlayerEffect {
        let number = self.digits.parse::<u32>().ok();
        self.digits.clear();
        match number {
            Some(number) => PlayerEffect::CommitNumber(number),
            None => PlayerEffect::Changed,
        }
    }

    /// The typed number is `channel`; zapping continues within `zap` (its group).
    pub fn jump(&mut self, zap: Vec<u32>, channel: u32) -> PlayerEffect {
        self.set_zap(zap, channel);
        self.started()
    }

    /// No channel has that number: say so in the overlay.
    pub fn not_found_number(&mut self, number: u32) -> PlayerEffect {
        self.not_found = Some(number);
        self.overlay = true;
        PlayerEffect::OverlayShown
    }
}
