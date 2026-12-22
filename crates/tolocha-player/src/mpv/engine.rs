//! [`MpvEngine`]: plays streams with libmpv and publishes [`EngineEvent`]s.

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use libmpv2::{Format, Mpv, mpv_end_file_reason, mpv_error};

use tolocha_core::timeshift::Window;
use tolocha_core::tracks::{Track, TrackKind};

use super::ffi::{self, MpvEvent};
use super::surface::MpvVideoSurface;
use crate::{EngineError, EngineEvent, PlayRequest, PlaybackStats, PlayerEngine};

// A list, not a requirement: when none of them can decode a stream (a codec or a profile the
// device does not do in hardware), mpv falls back on software decoding by itself (mpv manual,
// `--hwdec`), so such a stream still plays, only slower.
#[cfg(target_os = "android")]
const HWDEC: &str = "mediacodec,mediacodec-copy";
#[cfg(not(target_os = "android"))]
const HWDEC: &str = "auto-safe";

/// research.md R-04, plus `config=no` so a user's mpv.conf or scripts never change behaviour.
const OPTIONS: &[(&str, &str)] = &[
    ("config", "no"),
    ("vo", "libmpv"),
    ("hwdec", HWDEC),
    ("video-sync", "audio"),
    ("deinterlace", "auto"),
    ("cache", "yes"),
    ("cache-secs", "60"),
    // One ceiling for what is buffered (research.md R-30): what is not waiting to be seen is kept
    // to rewind, so the back buffer takes whatever the forward part leaves free.
    ("demuxer-max-bytes", "48MiB"),
    ("demuxer-max-back-bytes", "1MiB"),
    ("demuxer-donate-buffer", "yes"),
    ("cache-pause-initial", "no"),
    ("demuxer-readahead-secs", "5"),
    ("demuxer-lavf-probesize", "524288"),
    ("demuxer-lavf-analyzeduration", "1.0"),
    ("hls-bitrate", "max"),
    ("network-timeout", "10"),
    (
        "stream-lavf-o",
        "reconnect=1,reconnect_streamed=1,reconnect_delay_max=4",
    ),
    ("ytdl", "no"),
    ("load-scripts", "no"),
    ("osc", "no"),
    ("input-default-bindings", "no"),
    ("idle", "yes"),
    ("audio-client-name", "TolochaIPTV"),
];

const BUFFER_PERIOD: Duration = Duration::from_millis(500);

const PAUSED_FOR_CACHE: u64 = 1;
const CACHE_BUFFERING: u64 = 2;

/// State shared by the engine, its event thread and the video surface.
#[derive(Debug, Default)]
pub(super) struct Shared {
    subscribers: Mutex<Vec<Sender<EngineEvent>>>,
    /// Playlist entry id of the last file asked for. The event thread ignores the events of
    /// older files; an entry of a nested playlist has a newer id and counts.
    requested: AtomicI64,
    /// When the current `loadfile` was issued (SC-004).
    loaded_at: Mutex<Option<Instant>>,
    /// `PLAYBACK_RESTART` arrived: the surface emits `FirstFrame` after its next render.
    pub(super) awaiting_frame: AtomicBool,
    /// A surface renders the video; without one, `FirstFrame` is emitted on `PLAYBACK_RESTART`.
    pub(super) surface_attached: AtomicBool,
    /// Statistics are wanted.
    stats: AtomicBool,
}

impl Shared {
    pub(super) fn emit(&self, event: EngineEvent) {
        self.subscribers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|tx| tx.send(event.clone()).is_ok());
    }

    pub(super) fn elapsed(&self) -> Duration {
        self.loaded_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .map(|at| at.elapsed())
            .unwrap_or_default()
    }
}

/// The libmpv engine. The mpv core lives for the whole process (it is leaked on purpose: the
/// video surface borrows it from the UI render thread).
pub struct MpvEngine {
    mpv: &'static Mpv,
    shared: Arc<Shared>,
}

impl std::fmt::Debug for MpvEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MpvEngine").finish_non_exhaustive()
    }
}

impl MpvEngine {
    /// Starts libmpv and its event thread.
    pub fn new() -> Result<Self, EngineError> {
        Self::with_overrides(&[])
    }

    /// Starts libmpv with another `video-sync` mode (`--video-sync`, research.md R-27).
    pub fn with_video_sync(mode: &str) -> Result<Self, EngineError> {
        Self::with_overrides(&[("video-sync", mode)])
    }

    /// Tells mpv the refresh rate of the display: with the render API it cannot know it, and
    /// `video-sync=display-resample` needs it.
    pub fn set_display_fps(&self, fps: f64) {
        if let Err(err) = self.mpv.set_property("override-display-fps", fps) {
            log::warn!("libmpv did not take the display rate {fps}: {err}");
        }
    }

    /// Reads a numeric property of mpv from any thread (`None` while it has no value); for the
    /// playback timing counters of `--fps`.
    pub fn property_reader(&self) -> impl Fn(&str) -> Option<f64> + Send + Sync + 'static {
        let mpv = self.mpv;
        move |name| mpv.get_property::<f64>(name).ok()
    }

    /// The value of a property or of an `options/…` entry, as text; for tests and diagnostics.
    pub fn property(&self, name: &str) -> Option<String> {
        self.mpv.get_property::<String>(name).ok()
    }

    /// An engine without video or audio output, for tests and diagnostics: streams are opened
    /// and decoded, nothing is shown.
    pub fn headless() -> Result<Self, EngineError> {
        Self::with_overrides(&[("vo", "null"), ("ao", "null")])
    }

    fn with_overrides(overrides: &[(&str, &str)]) -> Result<Self, EngineError> {
        let mpv = Mpv::with_initializer(|init| {
            for (name, value) in OPTIONS.iter().chain(overrides) {
                init.set_option(name, *value)?;
            }
            Ok(())
        })
        .map_err(|err| {
            log::error!("libmpv could not start: {err}");
            EngineError::Internal
        })?;
        let mpv: &'static Mpv = Box::leak(Box::new(mpv));
        let client = mpv.create_client(Some("tolocha-events")).map_err(|err| {
            log::error!("libmpv event client: {err}");
            EngineError::Internal
        })?;
        let observed = client
            .disable_deprecated_events()
            .and_then(|()| {
                client.observe_property("paused-for-cache", Format::Flag, PAUSED_FOR_CACHE)
            })
            .and_then(|()| {
                client.observe_property("cache-buffering-state", Format::Int64, CACHE_BUFFERING)
            });
        if let Err(err) = observed {
            log::warn!("libmpv properties not observed: {err}");
        }
        let shared = Arc::new(Shared::default());
        let thread_shared = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("mpv-events".into())
            .spawn(move || Tracker::new(thread_shared).run(&client))
            .map_err(|err| {
                log::error!("could not start the mpv event thread: {err}");
                EngineError::Internal
            })?;
        log::info!("libmpv started (hwdec {HWDEC})");
        Ok(Self { mpv, shared })
    }

    /// Makes the surface that draws this engine's video under the UI. `on_update` is called
    /// from an mpv thread when a new frame is ready and must ask the UI to redraw.
    pub fn surface_factory(
        &self,
    ) -> impl FnOnce(Arc<dyn Fn() + Send + Sync>) -> MpvVideoSurface + 'static {
        let (mpv, shared) = (self.mpv, Arc::clone(&self.shared));
        move |on_update| MpvVideoSurface::new(mpv, shared, on_update)
    }
}

impl PlayerEngine for MpvEngine {
    fn play(&mut self, request: PlayRequest) -> Result<(), EngineError> {
        let mut options = Vec::new();
        if let Some(agent) = &request.user_agent {
            options.push(format!("user-agent={}", escape(agent)));
        }
        if let Some(referrer) = &request.referrer {
            options.push(format!("referrer={}", escape(referrer)));
        }
        // Per file, so that nothing picked on a channel reaches the next one (R-35).
        let audio = request.tracks.audio.as_ref();
        match audio.and_then(|a| a.language.as_deref()) {
            Some(language) => options.push(format!("alang={}", escape(language))),
            None => options.push("alang=".to_owned()),
        }
        match audio.filter(|a| a.language.is_none() && a.title.is_none()) {
            Some(by_position) => options.push(format!("aid={}", by_position.ordinal)),
            None => options.push("aid=auto".to_owned()),
        }
        options.push("sid=no".to_owned());
        let options = options.join(",");
        self.set_paused(false);
        self.shared.awaiting_frame.store(false, Ordering::SeqCst);
        *self
            .shared
            .loaded_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        let entry = ffi::loadfile(self.mpv, request.url.expose(), &options).map_err(|err| {
            // The error never contains the URL; log it as given by libmpv.
            log::warn!("loadfile of {} failed: {err}", request.url.redacted());
            EngineError::Internal
        })?;
        self.shared.requested.store(entry, Ordering::SeqCst);
        Ok(())
    }

    fn set_muted(&mut self, muted: bool) {
        if let Err(err) = self.mpv.set_property("mute", muted) {
            log::warn!("libmpv did not take mute={muted}: {err}");
        }
    }

    fn set_paused(&mut self, paused: bool) {
        if let Err(err) = self.mpv.set_property("pause", paused) {
            log::warn!("libmpv did not take pause={paused}: {err}");
        }
    }

    fn seek_by(&mut self, milliseconds: i64) {
        #[allow(clippy::cast_precision_loss)]
        let jump = milliseconds as f64 / 1000.0;
        // mpv ignores a jump out of the buffer and still answers that it went well.
        let reachable = self.mpv.get_property::<f64>("time-pos").is_ok_and(|from| {
            ffi::cache_state(self.mpv).is_some_and(|state| {
                state
                    .ranges
                    .iter()
                    .any(|&(start, end)| (start..=end).contains(&(from + jump)))
            })
        });
        if !reachable {
            self.shared.emit(EngineEvent::JumpIgnored(milliseconds));
            return;
        }
        let seconds = format!("{jump:.3}");
        if let Err(err) = self.mpv.command("seek", &[&seconds, "relative+exact"]) {
            log::warn!("mpv seek failed: {err}");
        }
    }

    fn select_audio(&mut self, id: Option<i64>) {
        let value = id.map_or_else(|| "auto".to_owned(), |id| id.to_string());
        if let Err(err) = self.mpv.set_property("aid", value.as_str()) {
            log::warn!("libmpv did not take the audio track: {err}");
            return;
        }
        // Only the active track is kept: without this the change waits for the buffer (R-33).
        if let Err(err) = self.mpv.command("drop-buffers", &[]) {
            log::warn!("mpv drop-buffers failed: {err}");
        }
    }

    fn select_subtitles(&mut self, id: Option<i64>) {
        let value = id.map_or_else(|| "no".to_owned(), |id| id.to_string());
        if let Err(err) = self.mpv.set_property("sid", value.as_str()) {
            log::warn!("libmpv did not take the subtitle track: {err}");
        }
    }

    fn set_stats(&mut self, enabled: bool) {
        self.shared.stats.store(enabled, Ordering::SeqCst);
    }

    fn stop(&mut self) {
        self.shared.awaiting_frame.store(false, Ordering::SeqCst);
        if let Err(err) = self.mpv.command("stop", &[]) {
            log::warn!("mpv stop failed: {err}");
        }
    }

    fn events(&self) -> Receiver<EngineEvent> {
        let (tx, rx) = mpsc::channel();
        self.shared
            .subscribers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(tx);
        rx
    }
}

/// mpv's escaping for a value in a key-value list: `%<byte length>%<value>`.
fn escape(value: &str) -> String {
    format!("%{}%{}", value.len(), value)
}

/// Turns mpv events of the current file into [`EngineEvent`]s, on the event thread.
struct Tracker {
    shared: Arc<Shared>,
    /// Playlist entry id of the last `START_FILE`.
    entry: i64,
    first_frame_done: bool,
    buffering: bool,
    /// When the buffer was last published.
    published: Instant,
    /// `BufferFull` was sent for this pause.
    full_sent: bool,
    /// The last list of tracks published for this file.
    tracks: Vec<Track>,
}

impl Tracker {
    fn new(shared: Arc<Shared>) -> Self {
        Self {
            shared,
            entry: 0,
            first_frame_done: false,
            buffering: false,
            published: Instant::now(),
            full_sent: false,
            tracks: Vec::new(),
        }
    }

    fn current(&self) -> bool {
        self.entry >= self.shared.requested.load(Ordering::SeqCst)
    }

    fn run(mut self, client: &Mpv) {
        loop {
            match ffi::wait_event(client) {
                MpvEvent::Shutdown => return,
                event => self.on_event(client, event),
            }
            if self.published.elapsed() >= BUFFER_PERIOD {
                self.published = Instant::now();
                self.publish_buffer(client);
                self.publish_tracks(client);
                self.publish_stats(client);
            }
        }
    }

    fn on_event(&mut self, client: &Mpv, event: MpvEvent) {
        if let MpvEvent::StartFile { entry } = event {
            self.entry = entry;
            if self.current() {
                self.first_frame_done = false;
                self.buffering = false;
                self.full_sent = false;
                self.tracks.clear();
                self.shared.emit(EngineEvent::Opening);
            }
            return;
        }
        if !self.current() {
            return;
        }
        match event {
            MpvEvent::PlaybackRestart => self.restarted(client),
            MpvEvent::EndFile { error, .. } if error < 0 => {
                let err = libmpv2::Error::Raw(error);
                log::warn!("stream ended with an error: {err}");
                self.shared.emit(EngineEvent::Failed(map_error(&err)));
            }
            MpvEvent::EndFile { reason, .. } => {
                // EOF on a live stream: the connection was lost (FR-020). Stop, quit and
                // redirect are not failures.
                if reason == mpv_end_file_reason::Eof {
                    self.shared.emit(EngineEvent::StreamLost);
                }
            }
            MpvEvent::VideoReconfig => {
                let width = client.get_property::<i64>("width");
                let height = client.get_property::<i64>("height");
                if let (Ok(width), Ok(height)) = (width, height) {
                    self.shared.emit(EngineEvent::VideoParams {
                        width: u32::try_from(width).unwrap_or(0),
                        height: u32::try_from(height).unwrap_or(0),
                        interlaced: client
                            .get_property::<bool>("deinterlace-active")
                            .unwrap_or(false),
                        hwdec: client
                            .get_property::<String>("hwdec-current")
                            .ok()
                            .filter(|h| !h.is_empty() && h != "no"),
                    });
                }
            }
            MpvEvent::Flag {
                userdata: PAUSED_FOR_CACHE,
                value: paused,
            } => {
                if paused && !self.buffering {
                    self.buffering = true;
                    let percent = client
                        .get_property::<i64>("cache-buffering-state")
                        .unwrap_or(0);
                    self.shared.emit(EngineEvent::Buffering {
                        percent: u8::try_from(percent.clamp(0, 100)).unwrap_or(0),
                    });
                } else if !paused && self.buffering {
                    self.buffering = false;
                    self.shared.emit(EngineEvent::Playing);
                }
            }
            MpvEvent::Int {
                userdata: CACHE_BUFFERING,
                value: percent,
            } if self.buffering => {
                self.shared.emit(EngineEvent::Buffering {
                    percent: u8::try_from(percent.clamp(0, 100)).unwrap_or(0),
                });
            }
            _ => {}
        }
    }

    /// The window the session limits its jumps with, and the end of a pause that filled up.
    fn publish_buffer(&mut self, client: &Mpv) {
        if !self.current() || !self.first_frame_done {
            return;
        }
        let Some(state) = ffi::cache_state(client) else {
            return;
        };
        let Ok(position) = client.get_property::<f64>("time-pos") else {
            return;
        };
        let paused = client.get_property::<bool>("pause").unwrap_or(false);
        // The range being played ends after the position (with a second of slack), but once the
        // buffer is full it may start at the next key frame, ahead of it.
        let range = state
            .ranges
            .iter()
            .filter(|(_, end)| position <= end + 1.0)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        // mpv has no range for a moment after a full buffer drops its beginning, and it would
        // ignore a jump without saying so: an empty window tells that none can be made.
        let (start, end) = range.copied().unwrap_or((position, position));
        self.shared.emit(EngineEvent::Buffer(Window {
            start_ms: milliseconds(start),
            position_ms: milliseconds(position),
            end_ms: milliseconds(end),
        }));
        if !paused {
            self.full_sent = false;
        } else if state.idle && !state.eof && !self.full_sent {
            self.full_sent = true;
            self.shared.emit(EngineEvent::BufferFull);
        }
    }

    /// Read here so that the interface thread never waits for mpv (R-37).
    fn publish_stats(&self, client: &Mpv) {
        if self.shared.stats.load(Ordering::SeqCst) && self.current() && self.first_frame_done {
            self.shared.emit(EngineEvent::Stats(stats(client)));
        }
    }

    /// Publishes the tracks when they or the selection change.
    fn publish_tracks(&mut self, client: &Mpv) {
        if !self.current() || !self.first_frame_done {
            return;
        }
        let Some(raw) = ffi::track_list(client) else {
            return;
        };
        let tracks = offered(raw);
        if tracks != self.tracks {
            self.tracks.clone_from(&tracks);
            self.shared.emit(EngineEvent::Tracks(tracks));
        }
    }

    fn restarted(&mut self, client: &Mpv) {
        if self.first_frame_done {
            self.shared.emit(EngineEvent::Playing);
            return;
        }
        self.first_frame_done = true;
        self.publish_tracks(client);
        let has_video = client.get_property::<String>("video-format").is_ok();
        if has_video && self.shared.surface_attached.load(Ordering::SeqCst) {
            // Measured on the render thread, after the frame is drawn (research.md R-04).
            self.shared.awaiting_frame.store(true, Ordering::SeqCst);
        } else {
            self.shared.emit(EngineEvent::FirstFrame {
                elapsed: self.shared.elapsed(),
            });
            self.shared.emit(EngineEvent::Playing);
        }
    }
}

fn stats(client: &Mpv) -> PlaybackStats {
    let int = |name: &str| {
        client
            .get_property::<i64>(name)
            .ok()
            .and_then(|v| u64::try_from(v).ok())
    };
    let small = |name: &str| int(name).and_then(|v| u32::try_from(v).ok());
    let real = |name: &str| {
        client
            .get_property::<f64>(name)
            .ok()
            .filter(|v| v.is_finite() && *v > 0.0)
    };
    let text = |name: &str| {
        client
            .get_property::<String>(name)
            .ok()
            .filter(|v| !v.is_empty())
    };
    let video = text("video-format");
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let thousandths = |v: f64| (v * 1000.0).round() as u64;
    PlaybackStats {
        width: video.as_ref().and_then(|_| small("width")),
        height: video.as_ref().and_then(|_| small("height")),
        fps_milli: video
            .as_ref()
            .and_then(|_| real("container-fps").or_else(|| real("estimated-vf-fps")))
            .and_then(|fps| u32::try_from(thousandths(fps)).ok()),
        hardware: video
            .as_ref()
            .and_then(|_| text("hwdec-current"))
            .map(|h| h != "no"),
        video_codec: video,
        audio_codec: text("audio-codec-name"),
        audio_channels: small("audio-params/channel-count"),
        audio_language: text("current-tracks/audio/lang"),
        bytes_per_second: int("cache-speed"),
        ahead_ms: real("demuxer-cache-duration").map(thousandths),
        dropped_frames: int("frame-drop-count").unwrap_or(0)
            + int("decoder-frame-drop-count").unwrap_or(0),
    }
}

/// The audio and subtitle tracks that can be shown, numbered within their kind. Teletext needs
/// a library that is not packaged, so it is not offered (R-34).
fn offered(raw: Vec<ffi::RawTrack>) -> Vec<Track> {
    let (mut audio, mut subtitles) = (0, 0);
    raw.into_iter()
        .filter_map(|track| {
            let (kind, count) = match track.kind.as_str() {
                "audio" => (TrackKind::Audio, &mut audio),
                "sub" if track.codec.as_deref() != Some("dvb_teletext") => {
                    (TrackKind::Subtitle, &mut subtitles)
                }
                _ => return None,
            };
            *count += 1;
            Some(Track {
                id: track.id,
                kind,
                ordinal: *count,
                language: track.language.filter(|l| !l.is_empty()),
                title: track.title.filter(|t| !t.is_empty()),
                selected: track.selected,
            })
        })
        .collect()
}

#[allow(clippy::cast_possible_truncation)]
fn milliseconds(seconds: f64) -> i64 {
    (seconds * 1000.0).round() as i64
}

fn map_error(error: &libmpv2::Error) -> EngineError {
    match error {
        libmpv2::Error::Raw(code) => match *code {
            mpv_error::LoadingFailed => EngineError::Network,
            mpv_error::UnknownFormat | mpv_error::Unsupported => EngineError::Unsupported,
            mpv_error::NothingToPlay => EngineError::Decode,
            _ => EngineError::Internal,
        },
        _ => EngineError::Internal,
    }
}

#[cfg(test)]
mod tests {
    use libmpv2::{Error, mpv_error};

    use super::*;

    #[test]
    fn teletext_and_video_are_not_offered() {
        let raw = |id, kind: &str, codec: &str| ffi::RawTrack {
            id,
            kind: kind.to_owned(),
            codec: Some(codec.to_owned()),
            ..ffi::RawTrack::default()
        };
        let tracks = offered(vec![
            raw(1, "video", "h264"),
            raw(1, "sub", "dvb_teletext"),
            raw(2, "sub", "dvb_subtitle"),
            raw(1, "audio", "aac"),
        ]);
        let seen: Vec<_> = tracks.iter().map(|t| (t.kind, t.id, t.ordinal)).collect();
        assert_eq!(
            seen,
            [(TrackKind::Subtitle, 2, 1), (TrackKind::Audio, 1, 1)]
        );
    }

    /// A stream the device cannot decode ends as a failure with a reason that the UI can tell the
    /// user, never as silence or a black screen.
    #[test]
    fn what_mpv_cannot_open_or_decode_becomes_an_engine_error() {
        let cases = [
            (mpv_error::LoadingFailed, EngineError::Network),
            (mpv_error::UnknownFormat, EngineError::Unsupported),
            (mpv_error::Unsupported, EngineError::Unsupported),
            (mpv_error::NothingToPlay, EngineError::Decode),
            (mpv_error::Generic, EngineError::Internal),
        ];
        for (code, expected) in cases {
            assert_eq!(map_error(&Error::Raw(code)), expected, "{code:?}");
        }
        assert_eq!(map_error(&Error::Null), EngineError::Internal);
    }
}
