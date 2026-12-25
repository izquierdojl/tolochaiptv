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
use crate::progress::{self, Progress, ProgressTracker, ProgressUpdate, Resume};
use crate::redact::SecretUrl;
use crate::timeshift::{Timeshift, Window};
use crate::tracks::{self, SubtitleChoice, Track, TrackChoice, TrackKind};
use crate::video::{Direction, END_MARGIN, Media, Transport, looks_like_video};

/// Time allowed from `play` to the first frame (FR-019).
pub const OPEN_TIMEOUT: Duration = Duration::from_secs(10);
/// The same for a video (specification 005, FR-052): going on halfway may need its whole index,
/// which some files carry at the end, before the first picture can even be asked for.
pub const VIDEO_OPEN_TIMEOUT: Duration = Duration::from_secs(60);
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

fn margin_ms() -> i64 {
    i64::try_from(END_MARGIN.as_millis()).unwrap_or(i64::MAX)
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
    /// Where a video starts; ignored when the source cannot jump.
    pub start_ms: Option<i64>,
    /// Taken for a video before opening it: its server may be slow to reach a point.
    pub video: bool,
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
    /// What kind of content was opened; once per opening, before `FirstFrame`.
    Media(Media),
    /// The data of a video ran out at this position: its end or a cut (research.md R-46).
    Ended {
        position_ms: i64,
    },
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
// Commands are few and short-lived: boxing the request would gain nothing.
#[allow(clippy::large_enum_variant)]
pub enum Command {
    Play(PlayRequest),
    Stop,
    Pause(bool),
    /// A jump of this many milliseconds, already limited to what is buffered.
    SeekBy(i64),
    /// A jump in a video to this point, already limited to its duration.
    SeekTo(i64),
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
    /// A video was cut and its server does not let it go on from there (FR-019).
    CannotContinue,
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
    Opening {
        channel: u32,
    },
    Playing {
        channel: u32,
    },
    Reconnecting {
        channel: u32,
        attempt: u8,
    },
    Failed {
        channel: u32,
        reason: FailReason,
    },
    /// A video reached its end.
    Ended {
        channel: u32,
    },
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
    /// A video reached its end (FR-018).
    Finished,
    /// A video goes on where it was left (FR-017).
    Resumed { position_ms: i64 },
    /// It was left halfway, but its server does not let it start there.
    CannotResume,
}

#[derive(Debug, Clone)]
struct Current {
    channel: u32,
    key: ChannelKey,
    name: String,
    request: Option<PlayRequest>,
    played: bool,
    /// Set once the engine has said what it opened.
    media: Option<Media>,
    /// The last position of a video.
    position_ms: i64,
    cut: Option<Cut>,
    /// Position and jumps, once known to be a video.
    transport: Option<Transport>,
    paused: bool,
    /// What was saved of it, until what it is has been checked.
    saved: Option<Progress>,
    tracker: Option<ProgressTracker>,
}

/// The cuts of a video that has not got past them, so that reconnections stay bounded
/// (research.md R-46).
#[derive(Debug, Clone, Copy)]
struct Cut {
    /// The furthest position it was cut at.
    position_ms: i64,
    attempts: u8,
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
    /// What the app has to store.
    updates: Vec<ProgressUpdate>,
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
            updates: Vec::new(),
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
        watching && !self.paused()
    }

    fn paused(&self) -> bool {
        self.timeshift.paused() || self.current.as_ref().is_some_and(|c| c.paused)
    }

    /// Position and jumps of the video being watched; `None` on a live channel.
    pub fn video(&self) -> Option<&Transport> {
        self.current.as_ref()?.transport.as_ref()
    }

    /// The video being played, when it can be moved.
    fn moving(&mut self) -> Option<&mut Transport> {
        if !matches!(self.state, PlaybackState::Playing { .. }) {
            return None;
        }
        self.current.as_mut()?.transport.as_mut()
    }

    /// One press of an arrow or of a jump button in a video (see [`Transport::step`]).
    pub fn step(&mut self, direction: Direction, repeat: bool, on_bar: bool) -> Vec<Command> {
        let now = self.clock.monotonic();
        let jump = self
            .moving()
            .and_then(|t| t.step(direction, repeat, on_bar, now));
        self.jumping(jump)
    }

    /// The arrow was let go.
    pub fn release(&mut self, on_bar: bool) -> Vec<Command> {
        let jump = self.moving().and_then(|t| t.release(on_bar));
        self.jumping(jump)
    }

    /// Enter or OK on the bar.
    pub fn commit(&mut self) -> Vec<Command> {
        let jump = self.moving().and_then(Transport::commit);
        self.jumping(jump)
    }

    /// Back with a jump pending: it is not made. `false` when there was none.
    pub fn cancel_seek(&mut self) -> bool {
        self.moving().is_some_and(Transport::cancel)
    }

    /// A point of the bar chosen with a pointer.
    pub fn seek_to(&mut self, ms: i64) -> Vec<Command> {
        let jump = self.moving().and_then(|t| t.seek_to(ms));
        self.jumping(jump)
    }

    /// From the beginning again (FR-017).
    pub fn restart(&mut self) -> Vec<Command> {
        self.seek_to(0)
    }

    /// The command of a jump the user made, if any.
    fn jumping(&mut self, target: Option<i64>) -> Vec<Command> {
        let Some(target) = target else {
            return Vec::new();
        };
        if let Some(current) = self.current.as_mut() {
            // Moving away from a cut gives all the attempts back.
            current.cut = None;
            // Where it cannot jump freely, only the engine knows whether it moved.
            if current.transport.as_ref().is_some_and(Transport::seekable) {
                current.position_ms = target;
                self.save_now();
            }
        }
        vec![Command::SeekTo(target)]
    }

    /// Asks to save where the video is: on pause, jump, change, exit, background and close.
    pub fn save_now(&mut self) {
        if let Some(current) = self.current.as_mut()
            && let Some(tracker) = current.tracker.as_mut()
        {
            self.updates.extend(tracker.save(current.position_ms));
        }
    }

    /// Nothing more of this playback is saved: marked by hand or history cleared.
    pub fn stop_tracking(&mut self) {
        if let Some(current) = self.current.as_mut() {
            current.saved = None;
            if let Some(tracker) = current.tracker.as_mut() {
                tracker.stop();
            }
        }
    }

    /// What has to be stored since the last call.
    pub fn take_progress(&mut self) -> Vec<ProgressUpdate> {
        std::mem::take(&mut self.updates)
    }

    pub fn state(&self) -> &PlaybackState {
        &self.state
    }

    /// When [`Session::tick`] must run next, if a timer is pending.
    pub fn next_deadline(&self) -> Option<Instant> {
        let timer = self.timer.map(|t| match t {
            Timer::OpenTimeout(at) | Timer::Reconnect(at) => at,
        });
        let jump = match self.state {
            PlaybackState::Playing { .. } => self.video().and_then(Transport::next_deadline),
            _ => None,
        };
        timer.into_iter().chain(jump).min()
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
        self.play_entry(channel, playlist, tracks, None)
    }

    /// Like [`Session::play_with_tracks`], with what was saved of the entry: a video left
    /// halfway goes on from there (FR-017).
    pub fn play_entry(
        &mut self,
        channel: &Channel,
        playlist: &Headers,
        tracks: TrackChoice,
        saved: Option<Progress>,
    ) -> Vec<Command> {
        self.save_now();
        self.timer = None;
        self.choice_pending = true;
        self.timeshift.reset();
        let mut current = Current {
            channel: channel.index,
            key: channel.key.clone(),
            name: channel.name.clone(),
            request: None,
            played: false,
            media: None,
            position_ms: 0,
            cut: None,
            transport: None,
            paused: false,
            saved: None,
            tracker: None,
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
            start_ms: progress::start_point(saved.as_ref()),
            video: saved.is_some() || looks_like_video(&channel.url),
        };
        current.saved = saved;
        current.request = Some(request.clone());
        self.current = Some(current);
        self.state = PlaybackState::Opening {
            channel: channel.index,
        };
        self.wait_for_picture();
        vec![Command::Play(request)]
    }

    /// Gives the entry being opened its time to show something.
    fn wait_for_picture(&mut self) {
        let video = self.current.as_ref().is_some_and(|c| match c.media {
            Some(media) => matches!(media, Media::Video { .. }),
            None => c.request.as_ref().is_some_and(|r| r.video),
        });
        let limit = if video {
            VIDEO_OPEN_TIMEOUT
        } else {
            OPEN_TIMEOUT
        };
        self.timer = Some(Timer::OpenTimeout(self.clock.monotonic() + limit));
    }

    /// There is a point of a video to leave behind.
    pub fn can_start_over(&self) -> bool {
        self.current.as_ref().is_some_and(|c| {
            let resumes = c.request.as_ref().is_some_and(|r| r.start_ms.is_some());
            let moved = matches!(c.media, Some(Media::Video { .. })) && c.position_ms > 0;
            resumes || moved
        })
    }

    /// The video from its beginning (FR-053, FR-055), also while it is still being opened
    /// somewhere else or once that failed. What was saved stays until there is something new.
    pub fn start_over(&mut self) -> Vec<Command> {
        if matches!(self.state, PlaybackState::Playing { .. }) {
            return self.restart();
        }
        if !self.can_start_over() {
            return Vec::new();
        }
        let Some(current) = self.current.as_mut() else {
            return Vec::new();
        };
        current.saved = None;
        current.cut = None;
        current.position_ms = 0;
        let Some(request) = current.request.as_mut() else {
            return Vec::new();
        };
        request.start_ms = None;
        self.reopen()
    }

    /// Plays the current channel again (the "Reintentar" button). A video goes on from where it
    /// was, unless its server cannot jump there.
    pub fn retry(&mut self) -> Vec<Command> {
        let restart = matches!(
            self.state,
            PlaybackState::Failed {
                reason: FailReason::CannotContinue,
                ..
            }
        );
        let Some(current) = self.current.as_mut() else {
            return Vec::new();
        };
        current.cut = None;
        // Starting over because the server cannot jump: the position it had stays.
        if restart && let Some(tracker) = current.tracker.as_mut() {
            tracker.keep_until(current.position_ms);
        }
        let resume = (!restart && current.position_ms > 0).then_some(current.position_ms);
        let Some(request) = current.request.as_mut() else {
            return Vec::new();
        };
        if matches!(current.media, Some(Media::Video { .. })) {
            request.start_ms = resume;
        }
        self.reopen()
    }

    /// Opens the current entry as its request says now.
    fn reopen(&mut self) -> Vec<Command> {
        let Some(current) = self.current.as_ref() else {
            return Vec::new();
        };
        let Some(request) = current.request.clone() else {
            return Vec::new();
        };
        self.state = PlaybackState::Opening {
            channel: current.channel,
        };
        self.wait_for_picture();
        self.timeshift.reset();
        self.choice_pending = true;
        vec![Command::Play(request)]
    }

    pub fn stop(&mut self) -> Vec<Command> {
        self.save_now();
        self.timer = None;
        self.current = None;
        self.state = PlaybackState::Stopped;
        self.timeshift.reset();
        vec![Command::Stop]
    }

    /// Jumps one step within the buffer (FR-010).
    pub fn seek(&mut self, direction: Seek) -> (Vec<Command>, SeekOutcome) {
        if !matches!(self.state, PlaybackState::Playing { .. }) || self.video().is_some() {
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
        // A video pauses for as long as wanted (FR-011).
        if let Some(current) = self.current.as_mut().filter(|c| c.transport.is_some()) {
            current.paused = !current.paused;
            let outcome = if current.paused {
                PauseOutcome::Paused
            } else {
                PauseOutcome::Resumed(Duration::ZERO)
            };
            let paused = current.paused;
            if paused {
                self.save_now();
            }
            return (vec![Command::Pause(paused)], outcome);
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
            EngineEvent::Media(media) => {
                current.media = Some(media);
                // Only now is it known to be a video: its picture may take longer.
                if let (Media::Video { .. }, Some(request), Some(Timer::OpenTimeout(at))) =
                    (media, current.request.as_mut(), self.timer)
                    && !std::mem::replace(&mut request.video, true)
                {
                    let more = VIDEO_OPEN_TIMEOUT.saturating_sub(OPEN_TIMEOUT);
                    self.timer = Some(Timer::OpenTimeout(at + more));
                }
                current.paused = false;
                current.transport = match media {
                    Media::Video {
                        duration_ms,
                        seekable,
                    } => Some(Transport::new(duration_ms, seekable)),
                    Media::Live => None,
                };
                let resume = progress::resume_point(current.saved.as_ref(), media);
                let checked = current.saved.take().is_some();
                if current.tracker.is_none()
                    && let Media::Video { duration_ms, .. } = media
                {
                    current.tracker = Some(ProgressTracker::new(current.key.clone(), duration_ms));
                }
                if !checked {
                    return (Vec::new(), None);
                }
                match resume {
                    Resume::FromStart => (Vec::new(), None),
                    Resume::At(position_ms) => {
                        if matches!(media, Media::Video { seekable: true, .. }) {
                            current.position_ms = position_ms;
                            (Vec::new(), Some(PlaybackEvent::Resumed { position_ms }))
                        } else {
                            if let Some(tracker) = current.tracker.as_mut() {
                                tracker.keep_until(position_ms);
                            }
                            (Vec::new(), Some(PlaybackEvent::CannotResume))
                        }
                    }
                    Resume::Stale => {
                        self.updates
                            .push(ProgressUpdate::Delete(current.key.clone()));
                        let was_asked = current
                            .request
                            .as_mut()
                            .and_then(|r| r.start_ms.take())
                            .is_some();
                        let back = was_asked && matches!(media, Media::Video { .. });
                        (
                            back.then_some(Command::SeekTo(0)).into_iter().collect(),
                            None,
                        )
                    }
                }
            }
            EngineEvent::Ended { position_ms } => {
                if matches!(current.media, Some(Media::Video { .. })) {
                    current.position_ms = position_ms;
                    self.video_ran_out()
                } else {
                    self.connection_lost(FailReason::Network)
                }
            }
            EngineEvent::StreamLost => self.connection_lost(FailReason::Network),
            EngineEvent::Failed(error) => {
                let reason = FailReason::from(error);
                match self.state {
                    PlaybackState::Playing { .. } | PlaybackState::Reconnecting { .. }
                        if matches!(error, EngineError::Network | EngineError::Timeout) =>
                    {
                        self.connection_lost(reason)
                    }
                    PlaybackState::Stopped
                    | PlaybackState::Failed { .. }
                    | PlaybackState::Ended { .. } => (Vec::new(), None),
                    _ => {
                        self.fail(channel, reason);
                        (Vec::new(), None)
                    }
                }
            }
            EngineEvent::Tracks(available) => (self.apply_choice(&available), None),
            EngineEvent::Buffer(window) => {
                if matches!(current.media, Some(Media::Video { .. }))
                    && matches!(self.state, PlaybackState::Playing { .. })
                {
                    current.position_ms = window.position_ms;
                    if let Some(transport) = current.transport.as_mut() {
                        transport.set_window(window);
                    }
                    if !current.paused
                        && let Some(tracker) = current.tracker.as_mut()
                    {
                        let now = self.clock.monotonic();
                        self.updates
                            .extend(tracker.observe(window.position_ms, now));
                    }
                    if current
                        .cut
                        .is_some_and(|cut| window.position_ms >= cut.position_ms + margin_ms())
                    {
                        current.cut = None;
                    }
                }
                self.timeshift.set_window(window);
                (Vec::new(), None)
            }
            EngineEvent::JumpIgnored(milliseconds) => {
                match current.transport.as_mut() {
                    Some(transport) => transport.refused(),
                    None => self.timeshift.undo(milliseconds),
                }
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
        let jump = self.moving().and_then(|t| t.tick(now));
        let jump = self.jumping(jump);
        if !jump.is_empty() {
            return jump;
        }
        let Some(timer) = self.timer else {
            return Vec::new();
        };
        let Some(channel) = self.current.as_ref().map(|c| c.channel) else {
            self.timer = None;
            return Vec::new();
        };
        match timer {
            Timer::OpenTimeout(at) if now >= at => match self.state {
                PlaybackState::Reconnecting { .. } => self.connection_lost(FailReason::Timeout).0,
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
                        self.wait_for_picture();
                        vec![Command::Play(request)]
                    }
                    None => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    /// The stream was lost while playing or during a reconnection attempt.
    fn connection_lost(&mut self, reason: FailReason) -> (Vec<Command>, Option<PlaybackEvent>) {
        let Some(current) = self.current.as_ref() else {
            return (Vec::new(), None);
        };
        let channel = current.channel;
        if matches!(current.media, Some(Media::Video { .. }))
            && matches!(
                self.state,
                PlaybackState::Playing { .. } | PlaybackState::Reconnecting { .. }
            )
        {
            return self.video_ran_out();
        }
        let attempt = match self.state {
            PlaybackState::Playing { .. } => 1,
            PlaybackState::Reconnecting { attempt, .. } => attempt.saturating_add(1),
            PlaybackState::Opening { .. } => {
                self.fail(channel, reason);
                return (Vec::new(), None);
            }
            PlaybackState::Stopped | PlaybackState::Failed { .. } | PlaybackState::Ended { .. } => {
                return (Vec::new(), None);
            }
        };
        match RECONNECT_DELAYS.get(usize::from(attempt) - 1) {
            Some(delay) => {
                self.state = PlaybackState::Reconnecting { channel, attempt };
                self.timer = Some(Timer::Reconnect(self.clock.monotonic() + *delay));
                (Vec::new(), None)
            }
            None => {
                self.fail(channel, FailReason::Network);
                (vec![Command::Stop], None)
            }
        }
    }

    /// A video stopped receiving data at its last position: the end, a cut to reconnect from, or
    /// an error (research.md R-46). Only the session decides it.
    fn video_ran_out(&mut self) -> (Vec<Command>, Option<PlaybackEvent>) {
        if !matches!(
            self.state,
            PlaybackState::Playing { .. } | PlaybackState::Reconnecting { .. }
        ) {
            // It ran out before its first picture.
            if let (PlaybackState::Opening { channel }, Some(_)) = (&self.state, &self.current) {
                let channel = *channel;
                self.fail(channel, FailReason::Network);
                return (vec![Command::Stop], None);
            }
            return (Vec::new(), None);
        }
        let Some(current) = self.current.as_mut() else {
            return (Vec::new(), None);
        };
        let Some(Media::Video {
            duration_ms,
            seekable,
        }) = current.media
        else {
            return (Vec::new(), None);
        };
        let channel = current.channel;
        let position = current.position_ms;
        if duration_ms - position <= margin_ms() {
            return self.finish(channel);
        }
        self.save_now();
        let Some(current) = self.current.as_mut() else {
            return (Vec::new(), None);
        };
        if !seekable {
            self.fail(channel, FailReason::CannotContinue);
            return (vec![Command::Stop], None);
        }
        let cut = current.cut.get_or_insert(Cut {
            position_ms: position,
            attempts: 0,
        });
        cut.position_ms = cut.position_ms.max(position);
        let Some(delay) = RECONNECT_DELAYS.get(usize::from(cut.attempts)) else {
            // No way past this point: a wrong duration near the end, an error before it.
            if position >= duration_ms / 100 * 95 {
                return self.finish(channel);
            }
            self.fail(channel, FailReason::Network);
            return (vec![Command::Stop], None);
        };
        cut.attempts += 1;
        let attempt = cut.attempts;
        if let Some(request) = current.request.as_mut() {
            request.start_ms = Some(position);
        }
        self.state = PlaybackState::Reconnecting { channel, attempt };
        self.timer = Some(Timer::Reconnect(self.clock.monotonic() + *delay));
        (Vec::new(), None)
    }

    fn finish(&mut self, channel: u32) -> (Vec<Command>, Option<PlaybackEvent>) {
        self.timer = None;
        self.state = PlaybackState::Ended { channel };
        if let Some(tracker) = self.current.as_mut().and_then(|c| c.tracker.as_mut()) {
            self.updates.extend(tracker.ended());
        }
        (Vec::new(), Some(PlaybackEvent::Finished))
    }

    fn fail(&mut self, channel: u32, reason: FailReason) {
        self.timer = None;
        self.state = PlaybackState::Failed { channel, reason };
    }
}
