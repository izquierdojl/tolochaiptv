//! Full-screen player (FR-014…FR-020, FR-022a): zapping within the current group, jumping by
//! number, the overlay panel and the error panel. Playback itself is driven by
//! `tolocha_core::playback::Session` in the app; this controller only decides what the user asked.

use std::time::Duration;

use tolocha_core::playback::{
    FailReason, PauseOutcome, PlaybackState, PlaybackStats, Seek, SeekOutcome,
};

use tolocha_core::tracks::{Track, TrackKind};
use tolocha_core::video::Direction as Jump;

use crate::input::{Action, Direction, InputContext};

/// The overlay hides after this long without interaction (FR-017).
pub const OVERLAY_TIMEOUT: Duration = Duration::from_secs(4);
/// Typed digits are committed after this pause (FR-016).
pub const DIGIT_TIMEOUT: Duration = Duration::from_millis(1500);
/// Longest channel number that can be typed.
pub const MAX_DIGITS: usize = 5;
/// Before the next video starts by itself (specification 004, FR-031).
pub const COUNTDOWN_SECONDS: u8 = 10;
/// Videos started by the countdown before it waits for the user (FR-032).
const MAX_CHAINED: u8 = 3;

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
            // An ended video leaves the player: there is nothing to show about it.
            PlaybackState::Stopped | PlaybackState::Ended { .. } => return None,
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
pub enum PanelButton {
    Back,
    Previous,
    SeekBack,
    Pause,
    SeekForward,
    /// A video from the start; only on videos.
    Restart,
    Next,
    Channels,
    Audio,
    Subtitles,
    Mute,
    Favorite,
    Keypad,
    Info,
    /// Desktop only.
    Fullscreen,
    /// The programmes of the channel; only with a guide.
    Schedule,
    /// The programme grid; only with a guide.
    Guide,
}

/// A short message over the video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerNotice {
    Muted,
    /// Seconds behind live after a jump; 0 is live.
    Behind(u32),
    /// There is no more that way; seconds behind live.
    Limit(u32),
    /// Jumping or pausing is not possible now.
    Unavailable,
    /// The pause ended because nothing more fitted (FR-028).
    Resumed,
    /// A video goes on where it was left.
    ContinuesAt {
        position_ms: i64,
    },
    /// It was left halfway, but the server does not let it start there.
    CannotResume,
    /// Where a jump in a video went.
    Position {
        position_ms: i64,
        duration_ms: i64,
    },
}

/// What is offered over a video that goes on halfway, while it waits or once it does
/// (specification 005, FR-053 and FR-056).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferButton {
    StartOver,
    Back,
}

/// What has the focus over the video (data-model.md "Capas del reproductor"): a single value, so
/// there is never more than one focused element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    /// The video, or the error panel when the channel failed.
    None,
    Panel {
        row: usize,
        column: usize,
    },
    /// The on-screen keypad, on this key.
    Keypad(usize),
    /// The channel list over the video.
    SideList,
    /// The position bar of a video.
    Bar,
    /// The buttons of [`Player::offer`], on this one.
    Offer(usize),
    /// The options shown when a video ends, on this one.
    End {
        index: usize,
    },
    /// The audio or subtitle menu, on this entry.
    TrackMenu {
        kind: TrackKind,
        index: usize,
    },
}

/// What is offered when a video ends, in the order shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndOption {
    Next,
    Cancel,
    SeeAgain,
    Back,
}

/// A video that ended: what follows it, and the seconds left to start it by itself.
#[derive(Debug, Clone, Copy)]
struct After {
    next: Option<u32>,
    countdown: Option<u8>,
}

/// A choice of the track menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEntry {
    /// No subtitles.
    Off { selected: bool },
    Track {
        id: i64,
        ordinal: u32,
        selected: bool,
    },
}

/// The data of the information overlay, in the order shown (FR-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfoField {
    Resolution,
    FrameRate,
    VideoFormat,
    /// "hardware" or "software".
    Decoding,
    AudioFormat,
    AudioChannels,
    AudioLanguage,
    ReceiveRate,
    Behind,
    Buffered,
    Dropped,
    /// Of the device, not of the stream (FR-035).
    Screen,
    Processor,
    Memory,
}

/// The state of the device shown with the information of the stream (FR-035).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SystemStats {
    pub screen: Option<ScreenMode>,
    /// Use of all the processors together, 0 to 100.
    pub processor_percent: Option<u8>,
    pub memory: Option<SystemMemory>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenMode {
    pub width: u32,
    pub height: u32,
    pub refresh_millihertz: Option<u32>,
}

/// In bytes. What the system can free at once does not count as used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemMemory {
    pub used: u64,
    pub total: u64,
}

/// Thousandths with up to two decimals: 59.94, 60.
fn thousandths(value: u32) -> String {
    let text = format!("{:.2}", f64::from(value) / 1000.0);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// What a track menu has to say besides its entries (FR-016, FR-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuMessage {
    NoAudio,
    SingleAudio,
    NoSubtitles,
    /// The channel is not playing yet, so its tracks are not known.
    Unavailable,
}

/// What the bar of a video shows, as the session says it (data-model.md `Player.media`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoState {
    pub duration_ms: i64,
    pub shown_ms: i64,
    pub loaded: (i64, i64),
    /// A jump is marked and not yet made.
    pub pending: bool,
}

/// The on-screen keypad, three columns: 1-9, then erase, 0 and OK.
pub const KEYPAD_COLUMNS: usize = 3;
pub const KEYPAD_ERASE: usize = 9;
pub const KEYPAD_ZERO: usize = 10;
pub const KEYPAD_OK: usize = 11;

/// Buttons of the error panel (FR-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorButton {
    Retry,
    /// The video from its beginning, instead of where it was left.
    StartOver,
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
    /// The video from its beginning, wherever it is or is being opened.
    StartOver,
    /// The overlay was shown or touched: (re)start its hide timer.
    OverlayShown,
    /// A digit was typed: (re)start the commit timer.
    DigitTyped,
    /// Look the typed number up and call [`Player::jump`] or [`Player::not_found`].
    CommitNumber(u32),
    ToggleFavorite(u32),
    ToggleFullscreen,
    SetMuted(bool),
    /// Ask the session and tell [`Player::sought`] what happened.
    Seek(Seek),
    /// Ask the session and tell [`Player::pause_changed`] what happened.
    TogglePause,
    /// An arrow in a video, held or not; `on_bar` when the bar has the focus.
    Step {
        direction: Jump,
        on_bar: bool,
    },
    /// A jump button: ten seconds, now.
    Jump(Jump),
    /// Make the marked jump.
    Commit,
    /// Forget the marked jump.
    CancelSeek,
    /// Go to this point of the video.
    SeekTo(i64),
    /// The video that ended, from the start.
    SeeAgain,
    SelectAudio(i64),
    SelectSubtitles(Option<i64>),
    /// The information was shown or hidden.
    SetStats(bool),
    OpenSideList,
    CloseSideList,
    /// The programmes of the channel on screen.
    OpenSchedule(u32),
    /// The data of what is on now in it, or [`Player::show_technical`] if there is nothing.
    ShowProgramme,
    OpenGrid,
    /// The side list has the focus: this action is for it.
    Side(Action),
    /// Back to the list with this channel focused (FR-018).
    Back(u32),
}

#[derive(Debug, Clone)]
pub struct Player {
    /// The channels of the group zapping moves through (FR-015), in display order.
    zap: Vec<u32>,
    position: usize,
    status: Status,
    /// The panel can be seen without having the focus.
    panel_visible: bool,
    layer: Layer,
    digits: String,
    /// The typed number matched no channel.
    not_found: Option<u32>,
    error_focus: ErrorButton,
    muted: bool,
    notice: Option<PlayerNotice>,
    /// The notice has not been given its time on screen yet.
    new_notice: bool,
    fullscreen_button: bool,
    /// The channel on screen has programmes.
    schedule_button: bool,
    /// The playlist has a programme guide.
    guide_button: bool,
    paused: bool,
    /// The tracks of the channel on screen.
    tracks: Vec<Track>,
    info_visible: bool,
    /// The statistics of the channel on screen and its delay behind live.
    stats: Option<(PlaybackStats, Duration)>,
    system: SystemStats,
    /// Set while a film or an episode is on screen.
    video: Option<VideoState>,
    /// Set once a video ends, until something else is played.
    after: Option<After>,
    /// Videos started in a row by the countdown, with nobody touching anything.
    chained: u8,
    /// The video goes on from a point that can be left behind.
    resumable: bool,
    /// It is taking long to open.
    slow: bool,
}

impl Player {
    /// Starts playing `channel`, zapping through `zap` (which should contain it).
    pub fn new(zap: Vec<u32>, channel: u32) -> Self {
        let mut player = Self {
            zap: Vec::new(),
            position: 0,
            status: Status::Loading,
            panel_visible: true,
            layer: Layer::None,
            digits: String::new(),
            not_found: None,
            error_focus: ErrorButton::Retry,
            muted: false,
            notice: None,
            new_notice: false,
            fullscreen_button: true,
            schedule_button: false,
            guide_button: false,
            paused: false,
            tracks: Vec::new(),
            info_visible: false,
            stats: None,
            system: SystemStats::default(),
            video: None,
            after: None,
            chained: 0,
            resumable: false,
            slow: false,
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
        self.panel_visible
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
    pub fn layer(&self) -> Layer {
        self.layer
    }
    /// The panel buttons, row by row, in display order (contracts/input-actions.md).
    pub fn panel_rows(&self) -> [Vec<PanelButton>; 2] {
        use PanelButton as B;
        let mut first = vec![
            B::Back,
            B::Previous,
            B::SeekBack,
            B::Pause,
            B::SeekForward,
            B::Next,
        ];
        if self.video.is_some() {
            first.insert(5, B::Restart);
        }
        [first, {
            let mut row = vec![
                B::Channels,
                B::Audio,
                B::Subtitles,
                B::Mute,
                B::Favorite,
                B::Keypad,
                B::Info,
            ];
            if self.guide_button {
                // Right after "Channels".
                row.insert(1, B::Guide);
            }
            if self.schedule_button {
                row.push(B::Schedule);
            }
            if self.fullscreen_button {
                row.push(B::Fullscreen);
            }
            row
        }]
    }
    /// Focused panel button as (row, column).
    pub fn panel_focus(&self) -> Option<(usize, usize)> {
        match self.layer {
            Layer::Panel { row, column } => Some((row, column)),
            _ => None,
        }
    }
    pub fn keypad(&self) -> Option<usize> {
        match self.layer {
            Layer::Keypad(key) => Some(key),
            _ => None,
        }
    }
    /// How keys are read in the player's current state.
    pub fn input_context(&self) -> InputContext {
        match self.layer {
            Layer::None if !self.error_shown() && self.video.is_some() => InputContext::Video,
            Layer::Bar => InputContext::Bar,
            Layer::End { .. } => InputContext::End,
            Layer::None if !self.error_shown() => InputContext::Playback,
            Layer::None | Layer::Panel { .. } | Layer::Keypad(_) | Layer::Offer(_) => {
                InputContext::Panel
            }
            Layer::SideList => InputContext::SideList,
            Layer::TrackMenu { .. } => InputContext::TrackMenu,
        }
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
        self.slow = false;
        self.fix_offer();
        if status != Status::Playing {
            self.paused = false;
        }
        if self.error_shown()
            && matches!(
                self.layer,
                Layer::Panel { .. } | Layer::Keypad(_) | Layer::Bar
            )
        {
            // Its buttons are hidden now: the error panel takes the focus.
            self.layer = Layer::None;
        }
        PlayerEffect::Changed
    }

    /// The video goes on from a point that can be left behind, as the session says.
    pub fn set_resumable(&mut self, resumable: bool) {
        self.resumable = resumable;
        if self.error_focus == ErrorButton::StartOver
            && !self.error_buttons().contains(&self.error_focus)
        {
            self.error_focus = ErrorButton::Retry;
        }
        self.fix_offer();
    }

    /// It has been opening for a while: say so, with a way out.
    pub fn set_slow(&mut self) -> PlayerEffect {
        if self.status != Status::Loading || self.slow {
            return PlayerEffect::None;
        }
        self.slow = true;
        PlayerEffect::Changed
    }

    pub fn slow(&self) -> bool {
        self.slow
    }

    /// The buttons of the error panel that the arrows reach.
    pub fn error_buttons(&self) -> Vec<ErrorButton> {
        let Status::Failed(reason) = self.status else {
            return Vec::new();
        };
        // Retrying where it cannot continue starts over already.
        let over = self.resumable && self.can_retry() && reason != FailReason::CannotContinue;
        [
            self.can_retry().then_some(ErrorButton::Retry),
            over.then_some(ErrorButton::StartOver),
            Some(ErrorButton::Next),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// What is offered now over the video, in the order shown.
    pub fn offer(&self) -> Vec<OfferButton> {
        if self.after.is_some() {
            return Vec::new();
        }
        match self.status {
            Status::Loading if self.slow => self
                .resumable
                .then_some(OfferButton::StartOver)
                .into_iter()
                .chain([OfferButton::Back])
                .collect(),
            Status::Playing if self.continuing() => vec![OfferButton::StartOver],
            _ => Vec::new(),
        }
    }

    fn continuing(&self) -> bool {
        matches!(self.notice, Some(PlayerNotice::ContinuesAt { .. }))
    }

    pub fn offer_focus(&self) -> Option<usize> {
        match self.layer {
            Layer::Offer(index) => Some(index),
            _ => None,
        }
    }

    /// The focus does not stay on a button that is gone.
    fn fix_offer(&mut self) {
        if let Layer::Offer(index) = self.layer {
            self.layer = match self.offer().len() {
                0 => Layer::None,
                n => Layer::Offer(index.min(n - 1)),
            };
        }
    }

    /// A button of the offer was clicked or activated.
    pub fn choose_offer(&mut self, index: usize) -> PlayerEffect {
        self.chained = 0;
        match self.offer().get(index) {
            Some(OfferButton::StartOver) => self.start_over(),
            Some(OfferButton::Back) => PlayerEffect::Back(self.channel()),
            None => PlayerEffect::None,
        }
    }

    fn start_over(&mut self) -> PlayerEffect {
        if self.continuing() {
            self.notice = None;
        }
        self.slow = false;
        if matches!(self.layer, Layer::Offer(_)) {
            self.layer = Layer::None;
        }
        PlayerEffect::StartOver
    }

    /// Actions while the offer has the focus; `None` lets them act on the player as usual.
    fn apply_offer(&mut self, index: usize, action: Action) -> Option<PlayerEffect> {
        let last = self.offer().len().saturating_sub(1);
        match action {
            Action::MoveFocus(Direction::Left | Direction::Previous) => {
                self.layer = Layer::Offer(index.saturating_sub(1));
            }
            Action::MoveFocus(Direction::Right | Direction::Next) => {
                self.layer = Layer::Offer((index + 1).min(last));
            }
            Action::MoveFocus(_) => {}
            Action::Activate if self.digits.is_empty() => return Some(self.choose_offer(index)),
            Action::Back if self.digits.is_empty() => {
                self.layer = Layer::None;
                if self.continuing() {
                    self.notice = None;
                }
            }
            _ => return None,
        }
        Some(PlayerEffect::Changed)
    }

    /// The entry after this one in the list zapping moves through, without going around.
    pub fn following(&self) -> Option<u32> {
        self.zap.get(self.position + 1).copied()
    }

    /// The video reached its end; `next` is the following entry if it is a video too.
    pub fn ended(&mut self, next: Option<u32>) -> PlayerEffect {
        if self.after.is_some() {
            return PlayerEffect::None;
        }
        // With the list over the video the user is choosing already.
        let listing = self.layer == Layer::SideList;
        let counts = next.is_some() && !listing && self.chained < MAX_CHAINED;
        self.after = Some(After {
            next,
            countdown: counts.then_some(COUNTDOWN_SECONDS),
        });
        self.panel_visible = false;
        self.paused = false;
        self.digits.clear();
        self.not_found = None;
        self.notice = None;
        if !listing {
            self.layer = Layer::End { index: 0 };
        }
        PlayerEffect::Changed
    }

    pub fn end_options(&self) -> Vec<EndOption> {
        let (Layer::End { .. }, Some(after)) = (self.layer, self.after) else {
            return Vec::new();
        };
        [
            after.next.map(|_| EndOption::Next),
            after.countdown.map(|_| EndOption::Cancel),
            Some(EndOption::SeeAgain),
            Some(EndOption::Back),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub fn end_focus(&self) -> Option<usize> {
        match self.layer {
            Layer::End { index } => Some(index),
            _ => None,
        }
    }

    pub fn countdown(&self) -> Option<u8> {
        self.after.and_then(|a| a.countdown)
    }

    pub fn next_channel(&self) -> Option<u32> {
        self.after.and_then(|a| a.next)
    }

    /// A second of the countdown went by.
    pub fn tick_countdown(&mut self) -> PlayerEffect {
        let Some(left) = self.countdown() else {
            return PlayerEffect::None;
        };
        if left > 1 {
            if let Some(after) = self.after.as_mut() {
                after.countdown = Some(left - 1);
            }
            return PlayerEffect::Changed;
        }
        let chained = self.chained + 1;
        let effect = self.step(1);
        self.chained = chained;
        effect
    }

    /// The countdown stops; the next video can still be chosen.
    pub fn cancel_countdown(&mut self) -> PlayerEffect {
        let Some(after) = self.after.as_mut() else {
            return PlayerEffect::None;
        };
        if after.countdown.take().is_none() {
            return PlayerEffect::None;
        }
        if let Layer::End { index } = &mut self.layer {
            *index = 0;
        }
        PlayerEffect::Changed
    }

    /// An option of the end was clicked or activated.
    pub fn choose_end(&mut self, index: usize) -> PlayerEffect {
        self.chained = 0;
        let Some(&option) = self.end_options().get(index) else {
            return PlayerEffect::None;
        };
        match option {
            EndOption::Next => self.step(1),
            EndOption::Cancel => self.cancel_countdown(),
            EndOption::SeeAgain => self.see_again(),
            EndOption::Back => PlayerEffect::Back(self.channel()),
        }
    }

    fn see_again(&mut self) -> PlayerEffect {
        let _ = self.started();
        PlayerEffect::SeeAgain
    }

    /// Actions on the options of the end; `None` lets them act as usual.
    fn apply_end(&mut self, index: usize, action: Action) -> Option<PlayerEffect> {
        let last = self.end_options().len().saturating_sub(1);
        let effect = match action {
            Action::MoveFocus(direction) => {
                let index = match direction {
                    Direction::Left | Direction::Previous => index.saturating_sub(1),
                    Direction::Right | Direction::Next => (index + 1).min(last),
                    Direction::Up | Direction::Down => index,
                };
                self.layer = Layer::End { index };
                PlayerEffect::Changed
            }
            Action::Activate if self.digits.is_empty() => self.choose_end(index),
            Action::Restart => self.see_again(),
            Action::Back if self.digits.is_empty() => PlayerEffect::Back(self.channel()),
            Action::SeekBack
            | Action::SeekForward
            | Action::TogglePause
            | Action::ToggleMute
            | Action::ToggleInfo
            | Action::OpenAudioMenu
            | Action::OpenSubtitleMenu
            | Action::ShowOverlay => PlayerEffect::None,
            _ => return None,
        };
        Some(effect)
    }

    pub fn apply(&mut self, action: Action) -> PlayerEffect {
        self.chained = 0;
        if let Layer::End { index } = self.layer
            && let Some(effect) = self.apply_end(index, action)
        {
            return effect;
        }
        if let Layer::Keypad(focused) = self.layer
            && let Some(effect) = self.apply_keypad(focused, action)
        {
            return effect;
        }
        if let Layer::Offer(index) = self.layer
            && let Some(effect) = self.apply_offer(index, action)
        {
            return effect;
        }
        if let Layer::Panel { row, column } = self.layer
            && let Some(effect) = self.apply_panel(row, column, action)
        {
            return effect;
        }
        if let Layer::TrackMenu { kind, index } = self.layer
            && let Some(effect) = self.apply_menu(kind, index, action)
        {
            return effect;
        }
        if self.layer == Layer::SideList {
            match action {
                Action::Activate | Action::Back if !self.digits.is_empty() => {}
                Action::MoveFocus(_)
                | Action::Activate
                | Action::Back
                | Action::ToggleFavorite
                | Action::ContextMenu => return PlayerEffect::Side(action),
                _ => {}
            }
        }
        if let Some(effect) = self.apply_video(action) {
            return effect;
        }
        match action {
            Action::Guide if self.guide_button => PlayerEffect::OpenGrid,
            Action::ToggleSideList => self.toggle_side_list(),
            Action::ToggleMute => self.toggle_mute(),
            Action::ToggleInfo => self.toggle_info(),
            Action::OpenAudioMenu => self.toggle_menu(TrackKind::Audio),
            Action::OpenSubtitleMenu => self.toggle_menu(TrackKind::Subtitle),
            Action::SeekBack => PlayerEffect::Seek(Seek::Back),
            Action::SeekForward => PlayerEffect::Seek(Seek::Forward),
            Action::TogglePause => PlayerEffect::TogglePause,
            Action::ChannelPrev | Action::MoveFocus(Direction::Up) => self.step(-1),
            Action::ChannelNext | Action::MoveFocus(Direction::Down) => self.step(1),
            Action::MoveFocus(
                Direction::Left | Direction::Right | Direction::Next | Direction::Previous,
            ) if self.error_shown() && self.can_retry() => {
                let buttons = self.error_buttons();
                let at = buttons
                    .iter()
                    .position(|b| *b == self.error_focus)
                    .unwrap_or(0);
                let back = matches!(
                    action,
                    Action::MoveFocus(Direction::Left | Direction::Previous)
                );
                let step = if back { buttons.len() - 1 } else { 1 };
                self.error_focus = buttons[(at + step) % buttons.len()];
                PlayerEffect::Changed
            }
            Action::Activate if self.error_shown() => match self.error_focus {
                ErrorButton::Retry => PlayerEffect::Retry,
                ErrorButton::StartOver => self.start_over(),
                ErrorButton::Next => self.step(1),
            },
            Action::Activate if !self.digits.is_empty() => self.commit_digits(),
            Action::Restart if self.resumable => self.start_over(),
            // The first press only moves there: nobody loses the point by opening the panel.
            Action::ShowOverlay
                if self.layer == Layer::None
                    && self.digits.is_empty()
                    && !self.offer().is_empty() =>
            {
                self.layer = Layer::Offer(0);
                PlayerEffect::Changed
            }
            Action::ShowOverlay | Action::Activate if !self.error_shown() => self.focus_panel(),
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

    pub fn video(&self) -> Option<VideoState> {
        self.video
    }

    /// What the session knows about the video, or `None` on a live channel.
    pub fn set_video(&mut self, video: Option<VideoState>) -> PlayerEffect {
        if video == self.video {
            return PlayerEffect::None;
        }
        self.video = video;
        if video.is_none() && self.layer == Layer::Bar {
            self.layer = Layer::None;
        }
        PlayerEffect::Changed
    }

    /// The mouse wheel: it changes channel, and does nothing on a video.
    pub fn wheel(&mut self, down: bool) -> PlayerEffect {
        self.chained = 0;
        if self.video.is_some() || self.after.is_some() {
            return PlayerEffect::None;
        }
        self.step(if down { 1 } else { -1 })
    }

    /// A point of the bar was pressed, as a fraction of the duration.
    pub fn point(&mut self, fraction: f32) -> PlayerEffect {
        self.chained = 0;
        let Some(video) = self.video else {
            return PlayerEffect::None;
        };
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        let ms = (video.duration_ms as f64 * f64::from(fraction.clamp(0.0, 1.0))) as i64;
        PlayerEffect::SeekTo(ms)
    }

    pub fn resumed_from(&mut self, position_ms: i64) -> PlayerEffect {
        self.say(PlayerNotice::ContinuesAt { position_ms });
        PlayerEffect::Changed
    }

    pub fn cannot_resume(&mut self) -> PlayerEffect {
        self.say(PlayerNotice::CannotResume);
        PlayerEffect::Changed
    }

    /// A jump was made: say where to.
    pub fn jumped(&mut self) -> PlayerEffect {
        let Some(video) = self.video else {
            return PlayerEffect::None;
        };
        self.say(PlayerNotice::Position {
            position_ms: video.shown_ms,
            duration_ms: video.duration_ms,
        });
        PlayerEffect::Changed
    }

    /// Actions that mean something else on a video; `None` lets them act as usual.
    fn apply_video(&mut self, action: Action) -> Option<PlayerEffect> {
        let video = self.video?;
        if self.error_shown() {
            return None;
        }
        let on_bar = self.layer == Layer::Bar;
        let effect = match action {
            Action::SeekBack | Action::SeekForward => PlayerEffect::Step {
                direction: if action == Action::SeekBack {
                    Jump::Back
                } else {
                    Jump::Forward
                },
                on_bar,
            },
            Action::Restart => PlayerEffect::SeekTo(0),
            Action::MoveFocus(Direction::Up | Direction::Down) if self.layer == Layer::None => {
                self.layer = Layer::Bar;
                self.show_overlay()
            }
            Action::MoveFocus(Direction::Up) if on_bar => PlayerEffect::OverlayShown,
            Action::MoveFocus(Direction::Down) if on_bar => self.focus_panel(),
            Action::Activate if on_bar && self.digits.is_empty() => PlayerEffect::Commit,
            Action::Back if on_bar && video.pending && self.digits.is_empty() => {
                PlayerEffect::CancelSeek
            }
            Action::Back if on_bar && self.digits.is_empty() => {
                self.layer = Layer::None;
                self.panel_visible = false;
                self.not_found = None;
                PlayerEffect::Changed
            }
            _ => return None,
        };
        Some(effect)
    }

    pub fn toggle_side_list(&mut self) -> PlayerEffect {
        if self.layer == Layer::SideList {
            return self.close_side_list();
        }
        // Choosing from the list is up to the user now.
        let _ = self.cancel_countdown();
        self.layer = Layer::SideList;
        self.panel_visible = false;
        self.not_found = None;
        PlayerEffect::OpenSideList
    }

    pub fn close_side_list(&mut self) -> PlayerEffect {
        if self.layer != Layer::SideList {
            return PlayerEffect::None;
        }
        // A video that ended has nothing to go back to but its options.
        self.layer = if self.after.is_some() {
            Layer::End { index: 0 }
        } else {
            Layer::None
        };
        PlayerEffect::CloseSideList
    }

    pub fn info_visible(&self) -> bool {
        self.info_visible
    }

    /// "Information": the programme on now, and from it the data of the stream. Without a guide,
    /// straight to these (specification 005, FR-064).
    fn toggle_info(&mut self) -> PlayerEffect {
        if self.schedule_button && !self.info_visible {
            return PlayerEffect::ShowProgramme;
        }
        self.toggle_technical()
    }

    /// The data of the stream, if they are not shown yet.
    pub fn show_technical(&mut self) -> PlayerEffect {
        if self.info_visible {
            return PlayerEffect::None;
        }
        self.toggle_technical()
    }

    fn toggle_technical(&mut self) -> PlayerEffect {
        self.info_visible = !self.info_visible;
        self.stats = None;
        self.system = SystemStats::default();
        PlayerEffect::SetStats(self.info_visible)
    }

    pub fn set_system_data(&mut self, system: SystemStats) -> PlayerEffect {
        if !self.info_visible {
            return PlayerEffect::None;
        }
        self.system = system;
        PlayerEffect::Changed
    }

    pub fn set_stats_data(&mut self, stats: PlaybackStats, behind: Duration) -> PlayerEffect {
        if !self.info_visible {
            return PlayerEffect::None;
        }
        self.stats = Some((stats, behind));
        PlayerEffect::Changed
    }

    /// Every datum, `None` when the stream or the system does not give it.
    pub fn info_rows(&self) -> [(InfoField, Option<String>); 14] {
        use InfoField as F;
        let stats = self.stats.as_ref().map(|s| &s.0);
        let behind = self.stats.as_ref().map(|s| format!("{} s", seconds(s.1)));
        let get = |read: &dyn Fn(&PlaybackStats) -> Option<String>| stats.and_then(read);
        [
            (
                F::Resolution,
                get(&|s| Some(format!("{}×{}", s.width?, s.height?))),
            ),
            (F::FrameRate, get(&|s| s.fps_milli.map(thousandths))),
            (F::VideoFormat, get(&|s| s.video_codec.clone())),
            (
                F::Decoding,
                get(&|s| {
                    let kind = if s.hardware? { "hardware" } else { "software" };
                    Some(kind.to_owned())
                }),
            ),
            (F::AudioFormat, get(&|s| s.audio_codec.clone())),
            (
                F::AudioChannels,
                get(&|s| Some(s.audio_channels?.to_string())),
            ),
            (F::AudioLanguage, get(&|s| s.audio_language.clone())),
            (
                F::ReceiveRate,
                get(&|s| {
                    #[allow(clippy::cast_precision_loss)]
                    let mbits = s.bytes_per_second? as f64 * 8.0 / 1_000_000.0;
                    Some(format!("{mbits:.1} Mbit/s"))
                }),
            ),
            (F::Behind, behind),
            (
                F::Buffered,
                get(&|s| Some(format!("{} s", s.ahead_ms? / 1000))),
            ),
            (F::Dropped, get(&|s| Some(s.dropped_frames.to_string()))),
            (
                F::Screen,
                self.system.screen.map(|s| {
                    let rate = s
                        .refresh_millihertz
                        .map(|r| format!(" · {} Hz", thousandths(r)))
                        .unwrap_or_default();
                    format!("{}×{}{rate}", s.width, s.height)
                }),
            ),
            (
                F::Processor,
                self.system.processor_percent.map(|p| format!("{p} %")),
            ),
            (
                F::Memory,
                self.system.memory.map(|m| {
                    #[allow(clippy::cast_precision_loss)]
                    let gib = |bytes: u64| bytes as f64 / f64::from(1 << 30);
                    format!("{:.1} / {:.1} GiB", gib(m.used), gib(m.total))
                }),
            ),
        ]
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn set_tracks(&mut self, tracks: Vec<Track>) -> PlayerEffect {
        self.tracks = tracks;
        let last = self.menu_entries().len().saturating_sub(1);
        if let Layer::TrackMenu { index, .. } = &mut self.layer {
            *index = (*index).min(last);
        }
        PlayerEffect::Changed
    }

    /// The entries of the open menu; none when there is nothing to choose from.
    pub fn menu_entries(&self) -> Vec<MenuEntry> {
        let Layer::TrackMenu { kind, .. } = self.layer else {
            return Vec::new();
        };
        self.entries(kind)
    }

    fn entries(&self, kind: TrackKind) -> Vec<MenuEntry> {
        let tracks: Vec<MenuEntry> = self
            .tracks
            .iter()
            .filter(|t| t.kind == kind)
            .map(|t| MenuEntry::Track {
                id: t.id,
                ordinal: t.ordinal,
                selected: t.selected,
            })
            .collect();
        if kind == TrackKind::Audio || tracks.is_empty() {
            return tracks;
        }
        let selected = !self.tracks.iter().any(|t| t.kind == kind && t.selected);
        std::iter::once(MenuEntry::Off { selected })
            .chain(tracks)
            .collect()
    }

    pub fn menu_message(&self) -> Option<MenuMessage> {
        let Layer::TrackMenu { kind, .. } = self.layer else {
            return None;
        };
        let count = self.tracks.iter().filter(|t| t.kind == kind).count();
        if self.tracks.is_empty() && self.status != Status::Playing {
            return Some(MenuMessage::Unavailable);
        }
        match (kind, count) {
            (TrackKind::Audio, 0) => Some(MenuMessage::NoAudio),
            (TrackKind::Audio, 1) => Some(MenuMessage::SingleAudio),
            (TrackKind::Subtitle, 0) => Some(MenuMessage::NoSubtitles),
            _ => None,
        }
    }

    /// Opens the menu of one kind of track, or closes it if it is the open one.
    pub fn toggle_menu(&mut self, kind: TrackKind) -> PlayerEffect {
        if matches!(self.layer, Layer::TrackMenu { kind: open, .. } if open == kind) {
            return self.close_menu();
        }
        let over_list = self.layer == Layer::SideList;
        let index = self
            .entries(kind)
            .iter()
            .position(|e| {
                matches!(
                    e,
                    MenuEntry::Off { selected: true } | MenuEntry::Track { selected: true, .. }
                )
            })
            .unwrap_or(0);
        self.layer = Layer::TrackMenu { kind, index };
        self.panel_visible = false;
        self.not_found = None;
        if over_list {
            PlayerEffect::CloseSideList
        } else {
            PlayerEffect::Changed
        }
    }

    pub fn close_menu(&mut self) -> PlayerEffect {
        if !matches!(self.layer, Layer::TrackMenu { .. }) {
            return PlayerEffect::None;
        }
        self.layer = Layer::None;
        PlayerEffect::Changed
    }

    /// An entry of the menu was clicked or activated.
    pub fn choose(&mut self, entry: usize) -> PlayerEffect {
        let Layer::TrackMenu { kind, .. } = self.layer else {
            return PlayerEffect::None;
        };
        let Some(&chosen) = self.entries(kind).get(entry) else {
            return PlayerEffect::None;
        };
        self.layer = Layer::None;
        match (kind, chosen) {
            // Changing the audio goes back to live, running (R-33).
            (TrackKind::Audio, MenuEntry::Track { id, selected, .. }) => {
                if selected {
                    return PlayerEffect::Changed;
                }
                // A video stays as it was (FR-010).
                self.paused &= self.video.is_some();
                PlayerEffect::SelectAudio(id)
            }
            (_, MenuEntry::Track { id, .. }) => PlayerEffect::SelectSubtitles(Some(id)),
            (_, MenuEntry::Off { .. }) => PlayerEffect::SelectSubtitles(None),
        }
    }

    /// Actions while a track menu is open; `None` lets them act on the player as usual.
    fn apply_menu(
        &mut self,
        kind: TrackKind,
        index: usize,
        action: Action,
    ) -> Option<PlayerEffect> {
        let last = self.entries(kind).len().saturating_sub(1);
        let index = match action {
            Action::MoveFocus(Direction::Up | Direction::Previous) => index.saturating_sub(1),
            Action::MoveFocus(Direction::Down | Direction::Next) => (index + 1).min(last),
            Action::Activate => return Some(self.choose(index)),
            Action::Back => return Some(self.close_menu()),
            Action::ChannelPrev | Action::ChannelNext => {
                self.layer = Layer::None;
                return None;
            }
            _ => return None,
        };
        self.layer = Layer::TrackMenu { kind, index };
        Some(PlayerEffect::Changed)
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn sought(&mut self, outcome: SeekOutcome) -> PlayerEffect {
        self.say(match outcome {
            SeekOutcome::Moved(behind) => PlayerNotice::Behind(seconds(behind)),
            SeekOutcome::Limit(behind) => PlayerNotice::Limit(seconds(behind)),
            SeekOutcome::Unavailable => PlayerNotice::Unavailable,
        });
        PlayerEffect::Changed
    }

    pub fn pause_changed(&mut self, outcome: PauseOutcome) -> PlayerEffect {
        match outcome {
            PauseOutcome::Paused => self.paused = true,
            PauseOutcome::Resumed(behind) => {
                self.paused = false;
                if self.video.is_none() {
                    self.say(PlayerNotice::Behind(seconds(behind)));
                }
            }
            PauseOutcome::Unavailable => self.say(PlayerNotice::Unavailable),
        }
        PlayerEffect::Changed
    }

    pub fn resumed_by_full_buffer(&mut self) -> PlayerEffect {
        self.paused = false;
        self.say(PlayerNotice::Resumed);
        PlayerEffect::Changed
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    /// The sound setting of the application run, for a new player (FR-014).
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        if muted {
            self.say(PlayerNotice::Muted);
        } else if self.notice == Some(PlayerNotice::Muted) {
            self.notice = None;
        }
    }

    fn toggle_mute(&mut self) -> PlayerEffect {
        self.set_muted(!self.muted);
        PlayerEffect::SetMuted(self.muted)
    }

    fn say(&mut self, notice: PlayerNotice) {
        self.notice = Some(notice);
        self.new_notice = true;
        self.fix_offer();
    }

    pub fn notice(&self) -> Option<PlayerNotice> {
        self.notice
    }

    /// `true` once for each notice: the app then starts its timer.
    pub fn take_new_notice(&mut self) -> bool {
        std::mem::take(&mut self.new_notice)
    }

    pub fn dismiss_notice(&mut self) -> PlayerEffect {
        // Its button has the focus: it waits for the answer.
        if self.offer_focus().is_some() && self.continuing() {
            return PlayerEffect::None;
        }
        match self.notice.take() {
            Some(_) => PlayerEffect::Changed,
            None => PlayerEffect::None,
        }
    }

    /// The silence indicator: with its notice, and whenever the panel can be seen (FR-015).
    pub fn muted_shown(&self) -> bool {
        self.muted && (self.panel_visible || self.notice == Some(PlayerNotice::Muted))
    }

    pub fn set_guide_button(&mut self, shown: bool) {
        self.guide_button = shown;
    }

    pub fn set_schedule_button(&mut self, shown: bool) {
        self.schedule_button = shown;
    }

    pub fn set_fullscreen_button(&mut self, shown: bool) {
        self.fullscreen_button = shown;
    }

    /// Opens the panel with the focus on it (FR-005).
    fn focus_panel(&mut self) -> PlayerEffect {
        let row = self.panel_rows()[0].clone();
        let column = row
            .iter()
            .position(|&b| b == PanelButton::Pause)
            .unwrap_or(0);
        self.layer = Layer::Panel { row: 0, column };
        self.show_overlay()
    }

    /// Actions while the panel has the focus; `None` lets them act on the player as usual.
    fn apply_panel(&mut self, row: usize, column: usize, action: Action) -> Option<PlayerEffect> {
        let rows = self.panel_rows();
        let last = rows.get(row)?.len().saturating_sub(1);
        let (row, column) = match action {
            // The bar of a video is above the first row.
            Action::MoveFocus(Direction::Up) if row == 0 && self.video.is_some() => {
                self.layer = Layer::Bar;
                return Some(self.show_overlay());
            }
            Action::MoveFocus(Direction::Left | Direction::Previous) => {
                (row, column.saturating_sub(1))
            }
            Action::MoveFocus(Direction::Right | Direction::Next) => (row, (column + 1).min(last)),
            Action::MoveFocus(Direction::Up | Direction::Down) => {
                let other = usize::from(action == Action::MoveFocus(Direction::Down));
                if other == row {
                    (row, column)
                } else {
                    let to = rows.get(other)?.len();
                    (other, closest(column, last + 1, to))
                }
            }
            Action::Activate | Action::ShowOverlay if self.digits.is_empty() => {
                return Some(self.press_control(row, column));
            }
            Action::Back if self.digits.is_empty() => {
                self.layer = Layer::None;
                self.panel_visible = false;
                self.not_found = None;
                return Some(PlayerEffect::Changed);
            }
            _ => return None,
        };
        self.layer = Layer::Panel { row, column };
        Some(self.show_overlay())
    }

    /// A panel button was clicked or activated.
    pub fn press_control(&mut self, row: usize, column: usize) -> PlayerEffect {
        self.chained = 0;
        let Some(button) = self
            .panel_rows()
            .get(row)
            .and_then(|r| r.get(column))
            .copied()
        else {
            return PlayerEffect::None;
        };
        // The keyboard goes on from the button that was clicked.
        self.layer = Layer::Panel { row, column };
        match button {
            PanelButton::Back => PlayerEffect::Back(self.channel()),
            PanelButton::Previous => self.step(-1),
            PanelButton::Next => self.step(1),
            PanelButton::Favorite => PlayerEffect::ToggleFavorite(self.channel()),
            PanelButton::Channels => self.toggle_side_list(),
            PanelButton::SeekBack if self.video.is_some() => PlayerEffect::Jump(Jump::Back),
            PanelButton::SeekForward if self.video.is_some() => PlayerEffect::Jump(Jump::Forward),
            PanelButton::SeekBack => PlayerEffect::Seek(Seek::Back),
            PanelButton::Pause => PlayerEffect::TogglePause,
            PanelButton::Restart => PlayerEffect::SeekTo(0),
            PanelButton::SeekForward => PlayerEffect::Seek(Seek::Forward),
            PanelButton::Mute => self.toggle_mute(),
            PanelButton::Audio => self.toggle_menu(TrackKind::Audio),
            PanelButton::Subtitles => self.toggle_menu(TrackKind::Subtitle),
            PanelButton::Info => self.toggle_info(),
            PanelButton::Schedule => PlayerEffect::OpenSchedule(self.channel()),
            PanelButton::Guide => PlayerEffect::OpenGrid,
            PanelButton::Fullscreen => PlayerEffect::ToggleFullscreen,
            PanelButton::Keypad => {
                self.layer = Layer::Keypad(0);
                self.digits.clear();
                self.not_found = None;
                self.panel_visible = true;
                PlayerEffect::Changed
            }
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
                self.digits.clear();
                self.close_keypad();
                return Some(PlayerEffect::OverlayShown);
            }
            _ => {
                self.layer = Layer::None;
                return None;
            }
        };
        self.layer = Layer::Keypad(moved);
        Some(PlayerEffect::Changed)
    }

    /// A keypad key was clicked or activated. Nothing is committed by time: the user presses
    /// OK, as moving with a D-pad is slow.
    pub fn press_key(&mut self, key: usize) -> PlayerEffect {
        if self.keypad().is_none() {
            return PlayerEffect::None;
        }
        self.layer = Layer::Keypad(key.min(KEYPAD_OK));
        match key {
            KEYPAD_ERASE => {
                self.digits.pop();
            }
            KEYPAD_OK => {
                self.layer = Layer::None;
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
        self.slow = false;
        self.resumable = false;
        if self.continuing() {
            self.notice = None;
        }
        self.fix_offer();
        self.paused = false;
        self.after = None;
        if matches!(self.layer, Layer::End { .. }) {
            self.layer = Layer::None;
        }
        self.tracks.clear();
        self.stats = None;
        // What the next entry is will be known when it opens.
        self.video = None;
        if matches!(self.layer, Layer::TrackMenu { .. } | Layer::Bar) {
            self.layer = Layer::None;
        }
        if self.muted {
            self.say(PlayerNotice::Muted);
        }
        self.panel_visible = self.layer != Layer::SideList;
        self.digits.clear();
        self.not_found = None;
        if matches!(self.layer, Layer::Keypad(_)) {
            self.layer = Layer::None;
        }
        PlayerEffect::Play(self.channel())
    }

    /// Back from the keypad to the button that opened it.
    fn close_keypad(&mut self) {
        let row = self.panel_rows()[1].clone();
        let column = row
            .iter()
            .position(|&b| b == PanelButton::Keypad)
            .unwrap_or(0);
        self.layer = Layer::Panel { row: 1, column };
    }

    pub fn show_overlay(&mut self) -> PlayerEffect {
        self.chained = 0;
        // The panel stays away while something else is over the video.
        if matches!(
            self.layer,
            Layer::SideList | Layer::TrackMenu { .. } | Layer::End { .. }
        ) {
            return PlayerEffect::None;
        }
        self.panel_visible = true;
        PlayerEffect::OverlayShown
    }

    /// The overlay timer fired.
    pub fn hide_overlay(&mut self) -> PlayerEffect {
        // The keypad stays until the user confirms or closes it.
        // A paused picture keeps its controls.
        let marking = self.video.is_some_and(|v| v.pending);
        if !self.panel_visible || self.keypad().is_some() || self.paused || marking {
            return PlayerEffect::None;
        }
        self.panel_visible = false;
        if matches!(self.layer, Layer::Panel { .. } | Layer::Bar) {
            self.layer = Layer::None;
        }
        self.not_found = None;
        PlayerEffect::Changed
    }

    pub fn toggle_overlay(&mut self) -> PlayerEffect {
        self.chained = 0;
        if matches!(self.layer, Layer::End { .. }) {
            return PlayerEffect::None;
        }
        if matches!(self.layer, Layer::TrackMenu { .. }) {
            return self.close_menu();
        }
        if self.panel_visible {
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
        self.panel_visible = true;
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
        self.panel_visible = true;
        PlayerEffect::OverlayShown
    }
}

/// The button of a row of `to` buttons horizontally closest to `column` of a row of `from`, both
/// rows being centred.
fn closest(column: usize, from: usize, to: usize) -> usize {
    // Twice the distance from the centre of the row, to stay in integers.
    let offset = 2 * column as i64 + 1 - from as i64;
    let target = (offset + to as i64) / 2;
    usize::try_from(target)
        .unwrap_or(0)
        .min(to.saturating_sub(1))
}

/// Rounded to the nearest second, for the notices.
fn seconds(behind: Duration) -> u32 {
    u32::try_from((behind.as_millis() + 500) / 1000).unwrap_or(u32::MAX)
}
