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
            Action::ShowOverlay | Action::Activate => self.show_overlay(),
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
        PlayerEffect::Play(self.channel())
    }

    pub fn show_overlay(&mut self) -> PlayerEffect {
        self.overlay = true;
        PlayerEffect::OverlayShown
    }

    /// The overlay timer fired.
    pub fn hide_overlay(&mut self) -> PlayerEffect {
        if !self.overlay {
            return PlayerEffect::None;
        }
        self.overlay = false;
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
