//! Playback session: the state machine of data-model.md "Reproducción" (FR-017, FR-019,
//! FR-020, FR-022a, FR-022b; contracts/player-engine.md).
//!
//! The session is pure: it does not own the engine. Every call returns the [`Command`]s the app
//! must send to the `PlayerEngine`, and timers advance through [`Session::tick`] with the
//! injected [`Clock`].

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::identity::ChannelKey;
use crate::model::{Channel, StreamProtocol};
use crate::ports::Clock;
use crate::redact::SecretUrl;
use crate::timeshift::{Timeshift, Window};
use crate::tracks::{self, SubtitleChoice, Track, TrackChoice, TrackKind};

/// Time allowed from `play` to the first frame (FR-019).
pub const OPEN_TIMEOUT: Duration = Duration::from_secs(10);
/// Waits before each reconnection attempt (FR-020).
pub const RECONNECT_DELAYS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];

/// User-Agent and Referer sent with a request (FR-022b).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Headers {
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
}

/// Channel values win over the playlist's, which win over the app default User-Agent. There is
/// no default Referer.
pub fn resolve_headers(channel: &Channel, playlist: &Headers, default_user_agent: &str) -> Headers {
    Headers {
        user_agent: channel
            .user_agent
            .clone()
            .or_else(|| playlist.user_agent.clone())
            .or_else(|| Some(default_user_agent.to_owned())),
        referrer: channel
            .referrer
            .clone()
            .or_else(|| playlist.referrer.clone()),
    }
}

/// Everything the engine needs to open a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayRequest {
    /// Never logged in clear.
    pub url: SecretUrl,
    /// Never `Unsupported`: the session filters those.
    pub protocol: StreamProtocol,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
    /// What was chosen on this channel; subtitles start off.
    pub tracks: TrackChoice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    #[error("network error")]
    Network,
    #[error("HTTP status {0}")]
    Http(u16),
    #[error("the stream could not be decoded")]
    Decode,
    #[error("unsupported format")]
    Unsupported,
    #[error("the stream did not answer in time")]
    Timeout,
    #[error("internal player error")]
    Internal,
}

/// What the engine knows about the stream being played; what it does not know stays empty.
/// Never carries the address (FR-021).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaybackStats {
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Frames per second, in thousandths.
    pub fps_milli: Option<u32>,
    pub video_codec: Option<String>,
    /// Decoded by the hardware.
    pub hardware: Option<bool>,
    pub audio_codec: Option<String>,
    pub audio_channels: Option<u32>,
    pub audio_language: Option<String>,
    /// Reception speed.
    pub bytes_per_second: Option<u64>,
    /// Buffered and not yet seen.
    pub ahead_ms: Option<u64>,
    pub dropped_frames: u64,
}

/// Events published by the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    Opening,
    /// The first frame was shown: the end of zapping (SC-004).
    FirstFrame {
        elapsed: Duration,
    },
    Buffering {
        percent: u8,
    },
    Playing,
    /// Network cut or unexpected end of a live stream.
    StreamLost,
    Failed(EngineError),
    VideoParams {
        width: u32,
        height: u32,
        interlaced: bool,
        hwdec: Option<String>,
    },
    /// A new frame is ready to draw.
    FrameReady,
    /// What is kept in memory, twice a second.
    Buffer(Window),
    /// A `SeekBy` of these milliseconds was out of the buffer and nothing moved.
    JumpIgnored(i64),
    /// Paused and nothing more fits; never when the stream was cut.
    BufferFull,
    /// The tracks of the channel, when they are known and whenever they or the selection change.
    Tracks(Vec<Track>),
    /// Twice a second while asked for.
    Stats(PlaybackStats),
}

/// What the app must do with the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Play(PlayRequest),
    Stop,
    Pause(bool),
    /// A jump of this many milliseconds, already limited to what is buffered.
    SeekBy(i64),
    /// An audio track, or the default one. What was buffered is dropped.
    SelectAudio(Option<i64>),
    /// A subtitle track, or none.
    SelectSubtitles(Option<i64>),
}

/// Which way to jump within the buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seek {
    Back,
    Forward,
}

/// What a jump did; the durations are the delay behind live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeekOutcome {
    Moved(Duration),
    /// There is no more that way.
    Limit(Duration),
    /// Nothing is playing.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseOutcome {
    Paused,
    Resumed(Duration),
    Unavailable,
}

/// Why playback stopped with an error (FR-019, FR-022a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailReason {
    Timeout,
    Network,
    Http(u16),
    Decode,
    UnsupportedFormat,
    Internal,
}

impl From<EngineError> for FailReason {
    fn from(error: EngineError) -> Self {
        match error {
            EngineError::Network => Self::Network,
            EngineError::Http(code) => Self::Http(code),
            EngineError::Decode => Self::Decode,
            EngineError::Unsupported => Self::UnsupportedFormat,
            EngineError::Timeout => Self::Timeout,
            EngineError::Internal => Self::Internal,
        }
    }
}

/// State shown by the player overlay. `channel` is the snapshot index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackState {
    Stopped,
    Opening { channel: u32 },
    Playing { channel: u32 },
    Reconnecting { channel: u32, attempt: u8 },
    Failed { channel: u32, reason: FailReason },
}

/// Facts other services consume; the session never writes to the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackEvent {
    /// The channel showed its first frame (history, US5).
    Played { key: ChannelKey, name: String },
    /// The pause ended by itself (FR-028).
    ResumedByFullBuffer { behind: Duration },
    /// The last jump could not be made.
    JumpIgnored,
}

#[derive(Debug, Clone)]
struct Current {
    channel: u32,
    key: ChannelKey,
    name: String,
    request: Option<PlayRequest>,
    played: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Timer {
    /// Fails with a timeout if no frame arrives (initial open or a reconnection attempt).
    OpenTimeout(Instant),
    /// Starts the next reconnection attempt.
    Reconnect(Instant),
}

pub struct Session {
    clock: Arc<dyn Clock>,
    default_user_agent: String,
    state: PlaybackState,
    current: Option<Current>,
    timer: Option<Timer>,
    timeshift: Timeshift,
    /// The remembered tracks still have to be checked against the ones of the open channel.
    choice_pending: bool,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("state", &self.state)
            .field("timer", &self.timer)
            .finish_non_exhaustive()
    }
}

impl Session {
    pub fn new(clock: Arc<dyn Clock>, default_user_agent: impl Into<String>) -> Self {
        Self {
            clock,
            default_user_agent: default_user_agent.into(),
            state: PlaybackState::Stopped,
            current: None,
            timer: None,
            timeshift: Timeshift::default(),
            choice_pending: false,
        }
    }

    /// The screen must not turn off nor show a screen saver (FR-033).
    pub fn needs_screen(&self) -> bool {
        let watching = matches!(
            self.state,
            PlaybackState::Opening { .. }
                | PlaybackState::Playing { .. }
                | PlaybackState::Reconnecting { .. }
        );
        watching && !self.timeshift.paused()
    }

    pub fn state(&self) -> &PlaybackState {
        &self.state
    }

    /// When [`Session::tick`] must run next, if a timer is pending.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.timer.map(|t| match t {
            Timer::OpenTimeout(at) | Timer::Reconnect(at) => at,
        })
    }

    /// Plays a channel, cancelling whatever was playing and every pending timer.
    pub fn play(&mut self, channel: &Channel, playlist: &Headers) -> Vec<Command> {
        self.play_with_tracks(channel, playlist, TrackChoice::default())
    }

    /// Like [`Session::play`], with the tracks remembered for the channel (FR-029).
    pub fn play_with_tracks(
        &mut self,
        channel: &Channel,
        playlist: &Headers,
        tracks: TrackChoice,
    ) -> Vec<Command> {
        self.timer = None;
        self.choice_pending = true;
        self.timeshift.reset();
        let mut current = Current {
            channel: channel.index,
            key: channel.key.clone(),
            name: channel.name.clone(),
            request: None,
            played: false,
        };
        if matches!(channel.protocol, StreamProtocol::Unsupported(_)) {
            self.state = PlaybackState::Failed {
                channel: channel.index,
                reason: FailReason::UnsupportedFormat,
            };
            self.current = Some(current);
            return vec![Command::Stop];
        }
        let headers = resolve_headers(channel, playlist, &self.default_user_agent);
        let request = PlayRequest {
            url: channel.url.clone(),
            protocol: channel.protocol.clone(),
            user_agent: headers.user_agent,
            referrer: headers.referrer,
            tracks,
        };
        current.request = Some(request.clone());
        self.current = Some(current);
        self.state = PlaybackState::Opening {
            channel: channel.index,
        };
        self.timer = Some(Timer::OpenTimeout(self.clock.monotonic() + OPEN_TIMEOUT));
        vec![Command::Play(request)]
    }

    /// Plays the current channel again (the "Reintentar" button).
    pub fn retry(&mut self) -> Vec<Command> {
        let Some(current) = self.current.as_ref() else {
            return Vec::new();
        };
        let Some(request) = current.request.clone() else {
            return Vec::new();
        };
        self.state = PlaybackState::Opening {
            channel: current.channel,
        };
        self.timer = Some(Timer::OpenTimeout(self.clock.monotonic() + OPEN_TIMEOUT));
        self.timeshift.reset();
        self.choice_pending = true;
        vec![Command::Play(request)]
    }

    pub fn stop(&mut self) -> Vec<Command> {
        self.timer = None;
        self.current = None;
        self.state = PlaybackState::Stopped;
        self.timeshift.reset();
        vec![Command::Stop]
    }

    /// Jumps one step within the buffer (FR-010).
    pub fn seek(&mut self, direction: Seek) -> (Vec<Command>, SeekOutcome) {
        if !matches!(self.state, PlaybackState::Playing { .. }) {
            return (Vec::new(), SeekOutcome::Unavailable);
        }
        let jump = match direction {
            Seek::Back => self.timeshift.rewind(),
            Seek::Forward => self.timeshift.forward(),
        };
        let behind = self.timeshift.behind();
        match jump {
            Some(ms) => (vec![Command::SeekBy(ms)], SeekOutcome::Moved(behind)),
            // Not live yet, but there is nowhere to jump to for a moment.
            None if direction == Seek::Forward && self.timeshift.can_catch_up() => {
                (Vec::new(), SeekOutcome::Unavailable)
            }
            None => (Vec::new(), SeekOutcome::Limit(behind)),
        }
    }

    /// Pauses or goes on (FR-027).
    pub fn toggle_pause(&mut self) -> (Vec<Command>, PauseOutcome) {
        if !matches!(self.state, PlaybackState::Playing { .. }) {
            return (Vec::new(), PauseOutcome::Unavailable);
        }
        let now = self.clock.monotonic();
        if self.timeshift.paused() {
            self.timeshift.resume(now);
            let behind = self.timeshift.behind();
            (vec![Command::Pause(false)], PauseOutcome::Resumed(behind))
        } else {
            self.timeshift.pause(now);
            (vec![Command::Pause(true)], PauseOutcome::Paused)
        }
    }

    /// The delay behind live.
    pub fn behind(&self) -> Duration {
        self.timeshift.behind()
    }

    /// What is chosen on the current channel.
    pub fn choice(&self) -> Option<&TrackChoice> {
        self.current
            .as_ref()
            .and_then(|c| c.request.as_ref())
            .map(|r| &r.tracks)
    }

    /// Changes the audio without reopening the channel (FR-017): it goes on live.
    pub fn select_audio(&mut self, track: &Track) -> Vec<Command> {
        let Some(request) = self.playing_request() else {
            return Vec::new();
        };
        request.tracks.audio = Some(track.reference());
        let mut commands = vec![Command::SelectAudio(Some(track.id))];
        if self.timeshift.paused() {
            commands.push(Command::Pause(false));
        }
        self.timeshift.reset();
        commands
    }

    /// Shows these subtitles, or none; the buffer stays.
    pub fn select_subtitles(&mut self, track: Option<&Track>) -> Vec<Command> {
        let Some(request) = self.playing_request() else {
            return Vec::new();
        };
        request.tracks.subtitles = Some(match track {
            Some(track) => SubtitleChoice::Track(track.reference()),
            None => SubtitleChoice::Off,
        });
        vec![Command::SelectSubtitles(track.map(|t| t.id))]
    }

    fn playing_request(&mut self) -> Option<&mut PlayRequest> {
        if !matches!(self.state, PlaybackState::Playing { .. }) {
            return None;
        }
        self.current.as_mut()?.request.as_mut()
    }

    /// The first list of tracks of an open channel: what was remembered is put in place if the
    /// engine did not start with it (research.md R-35).
    fn apply_choice(&mut self, available: &[Track]) -> Vec<Command> {
        if !std::mem::take(&mut self.choice_pending) {
            return Vec::new();
        }
        let Some(choice) = self.choice().cloned() else {
            return Vec::new();
        };
        let mut commands = Vec::new();
        if let Some(wanted) = &choice.audio {
            match tracks::find(available, TrackKind::Audio, wanted) {
                Some(track) if !track.selected => {
                    commands.push(Command::SelectAudio(Some(track.id)));
                    self.timeshift.reset();
                }
                Some(_) => {}
                // What it was opened with may have matched nothing at all.
                None if !available
                    .iter()
                    .any(|t| t.kind == TrackKind::Audio && t.selected) =>
                {
                    commands.push(Command::SelectAudio(None));
                }
                None => {}
            }
        }
        if let Some(SubtitleChoice::Track(wanted)) = &choice.subtitles
            && let Some(track) = tracks::find(available, TrackKind::Subtitle, wanted)
        {
            commands.push(Command::SelectSubtitles(Some(track.id)));
        }
        commands
    }

    /// Handles an engine event.
    pub fn on_event(&mut self, event: EngineEvent) -> (Vec<Command>, Option<PlaybackEvent>) {
        let Some(current) = self.current.as_mut() else {
            return (Vec::new(), None);
        };
        let channel = current.channel;
        match event {
            EngineEvent::FirstFrame { .. } | EngineEvent::Playing => {
                let first = matches!(event, EngineEvent::FirstFrame { .. });
                match self.state {
                    PlaybackState::Opening { .. } | PlaybackState::Reconnecting { .. } if first => {
                        self.state = PlaybackState::Playing { channel };
                        self.timer = None;
                        if !current.played {
                            current.played = true;
                            let played = PlaybackEvent::Played {
                                key: current.key.clone(),
                                name: current.name.clone(),
                            };
                            return (Vec::new(), Some(played));
                        }
                    }
                    _ => {}
                }
                (Vec::new(), None)
            }
            EngineEvent::StreamLost => (self.connection_lost(FailReason::Network), None),
            EngineEvent::Failed(error) => {
                let reason = FailReason::from(error);
                match self.state {
                    PlaybackState::Playing { .. } | PlaybackState::Reconnecting { .. }
                        if matches!(error, EngineError::Network | EngineError::Timeout) =>
                    {
                        (self.connection_lost(reason), None)
                    }
                    PlaybackState::Stopped | PlaybackState::Failed { .. } => (Vec::new(), None),
                    _ => {
                        self.fail(channel, reason);
                        (Vec::new(), None)
                    }
                }
            }
            EngineEvent::Tracks(available) => (self.apply_choice(&available), None),
            EngineEvent::Buffer(window) => {
                self.timeshift.set_window(window);
                (Vec::new(), None)
            }
            EngineEvent::JumpIgnored(milliseconds) => {
                self.timeshift.undo(milliseconds);
                (Vec::new(), Some(PlaybackEvent::JumpIgnored))
            }
            EngineEvent::BufferFull if self.timeshift.paused() => {
                self.timeshift.resume(self.clock.monotonic());
                let behind = self.timeshift.behind();
                (
                    vec![Command::Pause(false)],
                    Some(PlaybackEvent::ResumedByFullBuffer { behind }),
                )
            }
            EngineEvent::BufferFull
            | EngineEvent::Opening
            | EngineEvent::Buffering { .. }
            | EngineEvent::VideoParams { .. }
            | EngineEvent::Stats(_)
            | EngineEvent::FrameReady => (Vec::new(), None),
        }
    }

    /// Advances the timers.
    pub fn tick(&mut self) -> Vec<Command> {
        let now = self.clock.monotonic();
        let Some(timer) = self.timer else {
            return Vec::new();
        };
        let Some(channel) = self.current.as_ref().map(|c| c.channel) else {
            self.timer = None;
            return Vec::new();
        };
        match timer {
            Timer::OpenTimeout(at) if now >= at => match self.state {
                PlaybackState::Reconnecting { .. } => self.connection_lost(FailReason::Timeout),
                _ => {
                    self.fail(channel, FailReason::Timeout);
                    vec![Command::Stop]
                }
            },
            Timer::Reconnect(at) if now >= at => {
                self.timeshift.reset();
                self.choice_pending = true;
                let request = self.current.as_ref().and_then(|c| c.request.clone());
                match request {
                    Some(request) => {
                        self.timer = Some(Timer::OpenTimeout(now + OPEN_TIMEOUT));
                        vec![Command::Play(request)]
                    }
                    None => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    /// The stream was lost while playing or during a reconnection attempt.
    fn connection_lost(&mut self, reason: FailReason) -> Vec<Command> {
        let Some(channel) = self.current.as_ref().map(|c| c.channel) else {
            return Vec::new();
        };
        let attempt = match self.state {
            PlaybackState::Playing { .. } => 1,
            PlaybackState::Reconnecting { attempt, .. } => attempt.saturating_add(1),
            PlaybackState::Opening { .. } => {
                self.fail(channel, reason);
                return Vec::new();
            }
            PlaybackState::Stopped | PlaybackState::Failed { .. } => return Vec::new(),
        };
        match RECONNECT_DELAYS.get(usize::from(attempt) - 1) {
            Some(delay) => {
                self.state = PlaybackState::Reconnecting { channel, attempt };
                self.timer = Some(Timer::Reconnect(self.clock.monotonic() + *delay));
                Vec::new()
            }
            None => {
                self.fail(channel, FailReason::Network);
                vec![Command::Stop]
            }
        }
    }

    fn fail(&mut self, channel: u32, reason: FailReason) {
        self.timer = None;
        self.state = PlaybackState::Failed { channel, reason };
    }
}
