//! Playback (T072–T077): the player view on top of `playback::Session` and the engine.
//!
//! The session decides (timeouts, reconnections, history event); the engine plays; the player
//! controller interprets the keys. The player keeps the snapshot it started with, so a background
//! refresh never disturbs what is on screen (FR-008).

use std::io::Write as _;
use std::sync::Arc;
use std::time::Duration;

use slint::{ComponentHandle, Timer};
use tolocha_core::identity;
use tolocha_core::model::PlaylistId;
use tolocha_core::navigator::Navigator;
use tolocha_core::playback::{
    Command, EngineError, EngineEvent, Headers, PauseOutcome, PlaybackEvent, PlaybackState,
    SeekOutcome, Session,
};
use tolocha_core::snapshot::PlaylistSnapshot;
use tolocha_core::tracks::{TrackChoice, TrackKind};
use tolocha_player::{PlayerEngine, VideoSurface};
use tolocha_ui::controllers::browse::{BrowseEffect, GroupRef};
use tolocha_ui::controllers::player::{
    DIGIT_TIMEOUT, OVERLAY_TIMEOUT, Player, PlayerEffect, PlayerNotice, Status, SystemStats,
    VideoState,
};
use tolocha_ui::input::{Action, InputContext};
use tolocha_ui::present::{self, NowPlaying};
use tolocha_ui::video::VideoLayer;

use crate::diagnostics::{self, ZapBench, ZapStep};
use crate::platform::ScreenAwake;
use crate::platform::system::SystemWatch;
use tolocha_ui::{AppWindow, PlayerBridge, Screen};

use super::{SystemClock, Ui, View, post, with_ui};

/// User agent sent when neither the channel nor its playlist declares one (FR-022b).
const DEFAULT_USER_AGENT: &str = concat!("TolochaIPTV/", env!("CARGO_PKG_VERSION"));

/// Builds the video surface once the window exists; the argument asks the window to redraw.
pub type SurfaceFactory = Box<dyn FnOnce(Arc<dyn Fn() + Send + Sync>) -> Box<dyn VideoSurface>>;

/// The playback engine and its video surface, when the platform has one.
pub struct Engine {
    pub engine: Box<dyn PlayerEngine>,
    pub surface: SurfaceFactory,
    /// Reads the playback timing counters of mpv, for `--fps` (research.md R-27).
    pub timing: Option<Timing>,
}

/// Where the playback timing counters come from.
pub type Timing = Box<dyn Fn() -> diagnostics::SyncStats>;

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine").finish_non_exhaustive()
    }
}

/// How long `--bench-zap` shows each channel, and how long it waits for one.
const BENCH_DWELL: std::time::Duration = std::time::Duration::from_millis(500);
const BENCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(11);

/// How long a message over the video stays.
const NOTICE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);
/// The one with a button to start over needs time to reach it.
const OFFER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);
/// A video still opening after this long says so and offers a way out (FR-053).
const SLOW_OPENING: std::time::Duration = std::time::Duration::from_secs(5);

/// A diagnostic mode ends: its report goes to standard output and the app quits.
fn print_report(report: &str) {
    // Also in the log: on Android there is no stdout, `adb logcat` is where the report is read.
    log::info!("bench {report}");
    if let Err(err) = writeln!(std::io::stdout(), "{report}") {
        log::error!("could not write the report: {err}");
    }
    if let Err(err) = slint::quit_event_loop() {
        log::error!("could not quit: {err}");
    }
}

/// Playback state that outlives the player view.
pub(super) struct Playback {
    engine: Option<Box<dyn PlayerEngine>>,
    timing: Option<Timing>,
    pub(super) session: Session,
    video: Option<VideoLayer>,
    session_timer: Timer,
    slow_timer: Timer,
    countdown_timer: Timer,
    overlay_timer: Timer,
    digit_timer: Timer,
    notice_timer: Timer,
    /// Kept for the whole run and never stored (FR-014).
    muted: bool,
    awake: ScreenAwake,
    /// Runs while the information is visible.
    system: Option<SystemWatch>,
    /// The key being handled comes from holding it.
    pub(super) key_repeat: bool,
}

impl Playback {
    pub(super) fn available(&self) -> bool {
        self.engine.is_some()
    }
}

/// The player view.
pub(super) struct PlayerState {
    pub(super) player: Player,
    pub(super) snapshot: Arc<PlaylistSnapshot>,
    headers: Headers,
    /// Where Back returns to (the list or the search).
    back_to_search: bool,
    /// The folder the channel was chosen from, where the list returns to (FR-026).
    folder: Option<GroupRef>,
    /// Whose remembered tracks apply.
    pub(super) playlist: PlaylistId,
    /// The window was already full screen when the player opened.
    was_fullscreen: bool,
}

impl Playback {
    /// Starts forwarding the engine's events to the UI thread and hooks the video under `app`.
    pub(super) fn new(app: &AppWindow, engine: Option<Engine>) -> Self {
        let (engine, video, timing) = match engine {
            Some(Engine {
                engine,
                surface,
                timing,
            }) => {
                let events = engine.events();
                let spawned = std::thread::Builder::new()
                    .name("engine-events".into())
                    .spawn(move || {
                        while let Ok(event) = events.recv() {
                            post(move |ui| ui.on_engine_event(event));
                        }
                    });
                if let Err(err) = spawned {
                    log::error!("could not start the engine event thread: {err}");
                }
                let redraw: Arc<dyn Fn() + Send + Sync> =
                    Arc::new(tolocha_ui::video::redraw_requester(app));
                let video = match tolocha_ui::video::attach(app, surface(redraw)) {
                    Ok(layer) => Some(layer),
                    Err(err) => {
                        log::error!("video layer unavailable: {err:?}");
                        None
                    }
                };
                (Some(engine), video, timing)
            }
            None => {
                log::warn!("no playback engine on this platform");
                (None, None, None)
            }
        };
        Self {
            engine,
            timing,
            session: Session::new(Arc::new(SystemClock), DEFAULT_USER_AGENT),
            video,
            session_timer: Timer::default(),
            slow_timer: Timer::default(),
            countdown_timer: Timer::default(),
            overlay_timer: Timer::default(),
            digit_timer: Timer::default(),
            notice_timer: Timer::default(),
            muted: false,
            awake: ScreenAwake::default(),
            system: None,
            key_repeat: false,
        }
    }

    /// The data of the information, read only while it is visible.
    fn set_stats(&mut self, enabled: bool) {
        if let Some(engine) = self.engine.as_mut() {
            engine.set_stats(enabled);
        }
        self.system =
            enabled.then(|| SystemWatch::start(|stats| post(move |ui| ui.on_system_stats(stats))));
    }

    fn set_video(&self, active: bool) {
        if let Some(video) = &self.video {
            video.set_active(active);
        }
    }
}

impl Ui {
    /// Plays a channel full screen (FR-014), zapping through the selected group.
    pub(super) fn play(&mut self, channel: u32) {
        if matches!(&self.view, View::Player(_)) {
            self.play_from_side_list(channel);
            return;
        }
        let Some(state) = self.browse.as_mut() else {
            return;
        };
        state.browse.set_resume(None);
        let folder = state.browse.current_ref();
        let playlist = state.playlist;
        let zap = state.browse.zap_list();
        let snapshot = Arc::clone(state.browse.snapshot());
        let headers = self.playlist_headers();
        let back_to_search = matches!(self.view, View::Search(_));
        let mut player = Player::new(zap, channel);
        player.set_muted(self.playback.muted);
        player.set_fullscreen_button(!cfg!(target_os = "android"));
        let was_fullscreen = self.window().is_some_and(|a| a.window().is_fullscreen());
        self.view = View::Player(Box::new(PlayerState {
            player,
            snapshot,
            headers,
            back_to_search,
            folder,
            playlist,
            was_fullscreen,
        }));
        self.set_screen(Screen::Player);
        self.restart_notice_timer();
        self.playback.set_video(true);
        match &self.playback.video {
            Some(video) => video.when_ready(move || {
                with_ui(|ui| {
                    if matches!(&ui.view, View::Player(s) if s.player.channel() == channel) {
                        ui.start_channel(channel);
                    }
                });
            }),
            None => self.start_channel(channel),
        }
    }

    /// A channel chosen in the list over the video (FR-024): the player stays, and zapping goes
    /// on within its folder. The list's snapshot is taken, as a refresh may have moved channels.
    fn play_from_side_list(&mut self, channel: u32) {
        let (Some(browse), View::Player(state)) = (self.browse.as_mut(), &mut self.view) else {
            return;
        };
        browse.browse.set_resume(None);
        state.snapshot = Arc::clone(browse.browse.snapshot());
        state.folder = browse.browse.current_ref();
        let zap = browse.browse.zap_list();
        self.player_do(|p| p.jump(zap, channel));
    }

    fn open_side_list(&mut self) {
        let View::Player(state) = &self.view else {
            return;
        };
        let key = state
            .snapshot
            .channel(state.player.channel())
            .map(|c| c.key.clone());
        let channel = key.and_then(|key| {
            let browse = self.browse.as_ref()?;
            identity::resolve(browse.browse.snapshot(), &key)
        });
        self.browse_select(|b| {
            b.enter_side(channel.unwrap_or(0));
            BrowseEffect::GroupChanged
        });
        self.present_player();
    }

    fn close_side_list(&mut self) {
        self.browse_select(|b| {
            b.leave_side();
            BrowseEffect::GroupChanged
        });
        self.present_player();
    }

    /// Row of the channel on screen in the list over the video.
    fn playing_row(&self) -> Option<usize> {
        let View::Player(state) = &self.view else {
            return None;
        };
        let key = &state.snapshot.channel(state.player.channel())?.key;
        let browse = &self.browse.as_ref()?.browse;
        browse.row_of_channel(identity::resolve(browse.snapshot(), key)?)
    }

    /// The user agent and referrer of the shown playlist (FR-022b).
    pub(super) fn playlist_headers(&self) -> Headers {
        let Some(id) = self.browse.as_ref().map(|s| s.playlist) else {
            return Headers::default();
        };
        self.services
            .store
            .playlists()
            .ok()
            .and_then(|rows| rows.into_iter().find(|p| p.id == id))
            .map(|p| Headers {
                user_agent: p.user_agent,
                referrer: p.referrer,
            })
            .unwrap_or_default()
    }

    pub(super) fn start_channel(&mut self, channel: u32) {
        // The data of a programme of the channel left behind.
        self.close_card();
        // Just after starting, a video waits a moment for what the other devices know of it.
        if self.is_video_on_screen(channel) && self.wait_for_others(channel) {
            return;
        }
        let View::Player(state) = &self.view else {
            return;
        };
        let Some(c) = state.snapshot.channel(channel) else {
            return;
        };
        // Where it was left is needed first; it arrives in a moment.
        if self.progress.wait_for(state.playlist, channel) {
            return;
        }
        log::info!("playing channel #{channel}");
        // What the user chose here the last time (FR-029).
        let choice = self
            .services
            .store
            .track_choice(state.playlist, &c.key)
            .unwrap_or_else(|err| {
                log::warn!("could not read the chosen tracks: {err}");
                TrackChoice::default()
            });
        // What was watched until now belongs to the playlist it was playing from.
        self.playback.session.save_now();
        let updates_belong_to = state.playlist;
        let headers = state.headers.clone();
        let c = c.clone();
        self.drain_progress();
        self.progress.playing(updates_belong_to);
        let saved = self.progress.open(&c.key);
        let commands = self
            .playback
            .session
            .play_entry(&c, &headers, choice, saved);
        self.run_commands(commands);
        self.session_changed();
        self.watch_opening();
        // Where the previous one was left, for the other devices (FR-061).
        self.services.sharing.push();
        self.restart_overlay_timer();
    }

    fn is_video_on_screen(&self, channel: u32) -> bool {
        matches!(&self.view, View::Player(s) if s
            .snapshot
            .channel(channel)
            .is_some_and(|c| self.progress.is_video(&c.key, &c.url)))
    }

    /// A video that takes long to open says so.
    fn watch_opening(&mut self) {
        let channel = match &self.view {
            View::Player(state) => state.player.channel(),
            _ => return,
        };
        let video = self.is_video_on_screen(channel);
        if video {
            self.playback
                .slow_timer
                .start(slint::TimerMode::SingleShot, SLOW_OPENING, || {
                    with_ui(|ui| ui.player_do(Player::set_slow));
                });
        } else {
            self.playback.slow_timer.stop();
        }
    }

    /// Runs the session's commands; a synchronous engine error goes back to the session.
    fn run_commands(&mut self, commands: Vec<Command>) {
        let mut queue = std::collections::VecDeque::from(commands);
        while let Some(command) = queue.pop_front() {
            let failure = match (command, self.playback.engine.as_mut()) {
                (Command::Play(request), Some(engine)) => engine.play(request).err(),
                (Command::Play(_), None) => Some(EngineError::Internal),
                (Command::Stop, Some(engine)) => {
                    engine.stop();
                    None
                }
                (Command::Stop, None) => None,
                (Command::Pause(paused), Some(engine)) => {
                    engine.set_paused(paused);
                    None
                }
                (Command::SeekTo(ms), Some(engine)) => {
                    engine.seek_to(ms);
                    None
                }
                (Command::SeekBy(ms), Some(engine)) => {
                    engine.seek_by(ms);
                    None
                }
                (Command::SelectAudio(id), Some(engine)) => {
                    engine.select_audio(id);
                    None
                }
                (Command::SelectSubtitles(id), Some(engine)) => {
                    engine.select_subtitles(id);
                    None
                }
                (
                    Command::Pause(_)
                    | Command::SeekBy(_)
                    | Command::SeekTo(_)
                    | Command::SelectAudio(_)
                    | Command::SelectSubtitles(_),
                    None,
                ) => None,
            };
            if let Some(error) = failure {
                let (more, _) = self.playback.session.on_event(EngineEvent::Failed(error));
                queue.extend(more);
            }
        }
        self.update_awake();
        self.drain_progress();
    }

    fn on_system_stats(&mut self, mut stats: SystemStats) {
        if stats.screen.is_none() {
            stats.screen = self
                .window()
                .and_then(|app| crate::platform::window_screen(app.window()));
        }
        self.player_do(|p| p.set_system_data(stats));
    }

    pub(super) fn on_engine_event(&mut self, event: EngineEvent) {
        if let EngineEvent::FirstFrame { elapsed } = &event {
            log::info!("first frame after {} ms", elapsed.as_millis());
            self.bench_outcome(Some(*elapsed));
        }
        if let EngineEvent::VideoParams {
            width,
            height,
            interlaced,
            hwdec,
        } = &event
        {
            log::info!(
                "video {width}x{height}{} hwdec {}",
                if *interlaced { " interlaced" } else { "" },
                hwdec.as_deref().unwrap_or("no")
            );
        }
        if let EngineEvent::Tracks(tracks) = &event {
            let tracks = tracks.clone();
            self.player_do(|p| p.set_tracks(tracks));
        }
        if let EngineEvent::Stats(stats) = &event {
            let (stats, behind) = (stats.clone(), self.playback.session.behind());
            self.player_do(|p| p.set_stats_data(stats, behind));
            return;
        }
        // Twice a second; only the bar of a video depends on it.
        if let EngineEvent::Media(media) = event
            && let View::Player(state) = &self.view
            && let Some(channel) = state.snapshot.channel(state.player.channel())
        {
            self.progress.found(&channel.key, media);
        }
        let buffer_only = matches!(event, EngineEvent::Buffer(_));
        let (commands, fact) = self.playback.session.on_event(event);
        self.run_commands(commands);
        self.drain_progress();
        match fact {
            Some(PlaybackEvent::Played { key, name }) => self.on_played(key, &name),
            Some(PlaybackEvent::ResumedByFullBuffer { .. }) => {
                self.player_do(Player::resumed_by_full_buffer);
                self.restart_overlay_timer();
            }
            Some(PlaybackEvent::JumpIgnored) => {
                self.player_do(|p| p.sought(SeekOutcome::Unavailable));
            }
            Some(PlaybackEvent::Resumed { position_ms }) => {
                self.player_do(|p| p.resumed_from(position_ms));
            }
            Some(PlaybackEvent::CannotResume) => self.player_do(Player::cannot_resume),
            // Read from the state by `session_changed`, which `tick` reaches too.
            Some(PlaybackEvent::Finished) | None => {}
        }
        if !buffer_only {
            self.session_changed();
        } else if self.sync_video() {
            self.present_player();
        }
    }

    /// Gives the player what the session knows about the video; `true` if it changed.
    fn sync_video(&mut self) -> bool {
        let video = self.playback.session.video().map(|t| VideoState {
            duration_ms: t.duration_ms(),
            shown_ms: t.shown_ms(),
            loaded: t.loaded(),
            pending: t.pending(),
        });
        match &mut self.view {
            View::Player(state) => state.player.set_video(video) != PlayerEffect::None,
            _ => false,
        }
    }

    /// Carries out a jump of the user in a video and says where it goes.
    fn jump(&mut self, commands: Vec<Command>) {
        self.run_commands(commands);
        self.session_changed();
        self.player_do(Player::jumped);
    }

    /// An arrow was let go.
    pub(super) fn player_arrow_released(&mut self) {
        let View::Player(state) = &self.view else {
            return;
        };
        let on_bar = state.player.input_context() == InputContext::Bar;
        let commands = self.playback.session.release(on_bar);
        if !commands.is_empty() {
            self.run_commands(commands);
            self.session_changed();
        }
    }

    /// The session state may have changed: update the player and re-arm the session timer.
    fn session_changed(&mut self) {
        self.update_awake();
        self.drain_progress();
        if let PlaybackState::Ended { channel } = *self.playback.session.state() {
            self.playback.session_timer.stop();
            self.video_ended(channel);
            return;
        }
        let status = Status::from_session(self.playback.session.state());
        if let (View::Player(state), Some(status)) = (&mut self.view, status) {
            state
                .player
                .set_resumable(self.playback.session.can_start_over());
            state.player.set_status(status);
        }
        self.sync_video();
        self.present_player();
        if matches!(status, Some(Status::Failed(_))) {
            self.bench_outcome(None);
        }
        match self.playback.session.next_deadline() {
            Some(at) => {
                let wait = at.saturating_duration_since(std::time::Instant::now());
                self.playback.session_timer.start(
                    slint::TimerMode::SingleShot,
                    wait + Duration::from_millis(5),
                    || with_ui(Ui::session_tick),
                );
            }
            None => self.playback.session_timer.stop(),
        }
    }

    /// The end of a video: its options, with the countdown if another video follows (FR-031).
    fn video_ended(&mut self, channel: u32) {
        // The zap measure goes on by itself and needs no options.
        if self.bench.is_some() {
            self.bench_outcome(None);
            self.leave_player(channel);
            return;
        }
        let View::Player(state) = &self.view else {
            return;
        };
        if state.player.channel() != channel {
            return;
        }
        // Whether it is a video is known without connecting (R-51).
        let next = state.player.following().filter(|&next| {
            state
                .snapshot
                .channel(next)
                .is_some_and(|c| self.progress.is_video(&c.key, &c.url))
        });
        self.player_do(|p| p.ended(next));
    }

    /// The screen stays on while playing and during the countdown (FR-020, FR-033).
    fn update_awake(&mut self) {
        let counting = self.counting_down();
        self.playback
            .awake
            .set(counting || self.playback.session.needs_screen());
    }

    fn counting_down(&self) -> bool {
        matches!(&self.view, View::Player(s) if s.player.countdown().is_some())
    }

    /// Runs the countdown timer while there is one.
    fn sync_countdown(&mut self) {
        let counting = self.counting_down();
        if !counting {
            self.playback.countdown_timer.stop();
        } else if !self.playback.countdown_timer.running() {
            self.playback.countdown_timer.start(
                slint::TimerMode::Repeated,
                Duration::from_secs(1),
                || {
                    with_ui(|ui| {
                        ui.player_do(Player::tick_countdown);
                        ui.sync_countdown();
                    });
                },
            );
        }
        self.update_awake();
    }

    /// The app is no longer on screen: nothing starts with nobody in front.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(super) fn background(&mut self) {
        self.save_progress_now();
        self.player_do(Player::cancel_countdown);
        self.suspend_sharing();
    }

    fn session_tick(&mut self) {
        let commands = self.playback.session.tick();
        self.run_commands(commands);
        self.session_changed();
    }

    fn now_playing(&self) -> Option<NowPlaying> {
        let View::Player(state) = &self.view else {
            return None;
        };
        let c = state.snapshot.channel(state.player.channel())?;
        let behind = i64::try_from(self.playback.session.behind().as_secs()).unwrap_or(0);
        Some(NowPlaying {
            programme: self.guide_panel(c.tvg_id.as_deref(), &c.name, behind),
            name: c.name.clone(),
            group: state
                .snapshot
                .groups
                .get(c.group as usize)
                .map(|g| g.name.clone())
                .unwrap_or_default(),
            number: Some(c.number),
            favorite: self
                .browse
                .as_ref()
                .is_some_and(|b| b.browse.is_favorite(&c.key)),
        })
    }

    pub(super) fn present_player(&mut self) {
        let has_guide = match &self.view {
            View::Player(state) => self.guide_has(state.player.channel()),
            _ => return,
        };
        let grid = self.browse.as_ref().is_some_and(|s| s.browse.has_guide());
        if let View::Player(state) = &mut self.view {
            state.player.set_guide_button(grid);
            state.player.set_schedule_button(has_guide);
        }
        let (Some(app), View::Player(state)) = (self.window(), &self.view) else {
            return;
        };
        let now = self.now_playing().unwrap_or_default();
        present::player(&app, &state.player, &now);
        let next = state
            .player
            .next_channel()
            .and_then(|next| state.snapshot.channel(next))
            .map(|c| c.name.as_str())
            .unwrap_or_default();
        app.global::<PlayerBridge>().set_next_name(next.into());
        let row = self.playing_row().and_then(|row| i32::try_from(row).ok());
        app.global::<PlayerBridge>()
            .set_playing_row(row.unwrap_or(-1));
    }

    fn restart_overlay_timer(&mut self) {
        self.playback
            .overlay_timer
            .start(slint::TimerMode::SingleShot, OVERLAY_TIMEOUT, || {
                with_ui(|ui| ui.player_do(Player::hide_overlay));
            });
    }

    /// Applies a player action and carries out what it asks for.
    /// `--bench-startup`: times the first frame with the list, waits idle, reports and quits.
    pub(super) fn bench_startup(&mut self) -> Result<(), &'static str> {
        if !matches!(self.view, View::Browse) {
            return Err("--bench-startup needs a playlist with a saved copy");
        }
        let video = self
            .playback
            .video
            .as_ref()
            .ok_or("--bench-startup needs the renderer")?;
        video.on_first_frame(|| {
            let visible = diagnostics::process_age().unwrap_or_default();
            slint::Timer::single_shot(diagnostics::IDLE_WAIT, move || {
                let report = diagnostics::startup_report(visible, diagnostics::memory());
                print_report(&report);
            });
        });
        Ok(())
    }

    /// `--mem`: logs the private and resident memory every few seconds (research.md R-26).
    pub(super) fn watch_memory(&mut self) {
        let mut watch = diagnostics::MemWatch::default();
        self.mem_timer.start(
            slint::TimerMode::Repeated,
            diagnostics::MEM_PERIOD,
            move || match diagnostics::memory() {
                Some(memory) => log::info!("{}", watch.sample(memory)),
                None => log::warn!("--mem: this system does not report its memory"),
            },
        );
    }

    /// Counts the frames drawn and shows them each second (SC-006); with the player timing
    /// counters, `video_sync` names the mode in the `sync` line logged every few seconds.
    pub(super) fn show_fps(&mut self, video_sync: &str) {
        let Some(video) = self.playback.video.clone() else {
            log::warn!("--fps needs the video renderer");
            return;
        };
        if self.playback.timing.is_some() {
            let mode = video_sync.to_owned();
            self.sync_timer.start(
                slint::TimerMode::Repeated,
                diagnostics::SYNC_PERIOD,
                move || {
                    with_ui(|ui| {
                        if let Some(timing) = &ui.playback.timing {
                            log::info!("{}", diagnostics::sync_line(&timing(), &mode));
                        }
                    });
                },
            );
        }
        let app = self.app.clone();
        self.fps_timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_secs(1),
            move || {
                if let Some(app) = app.upgrade() {
                    let frames = i32::try_from(video.take_frames()).unwrap_or(i32::MAX);
                    app.global::<tolocha_ui::AppState>().set_fps(frames);
                }
            },
        );
    }

    /// Starts `--bench-zap` on the channel already chosen.
    pub(super) fn start_bench(&mut self) {
        self.bench = Some(ZapBench::default());
        self.bench_watch();
    }

    /// A channel is opening: give it a limit, as a silent stream must not stall the run.
    fn bench_watch(&mut self) {
        if let Some(bench) = &mut self.bench {
            bench.opened();
            self.bench_timer
                .start(slint::TimerMode::SingleShot, BENCH_TIMEOUT, || {
                    with_ui(|ui| ui.bench_outcome(None));
                });
        }
    }

    fn bench_outcome(&mut self, time: Option<std::time::Duration>) {
        match self.bench.as_mut().and_then(|b| b.outcome(time)) {
            None => {}
            Some(ZapStep::Next) => {
                self.bench_timer
                    .start(slint::TimerMode::SingleShot, BENCH_DWELL, || {
                        with_ui(|ui| {
                            ui.bench_watch();
                            ui.player_do(|p| p.step(1));
                        });
                    });
            }
            Some(ZapStep::Done(report)) => {
                self.bench = None;
                print_report(&report);
            }
        }
    }

    pub(super) fn player_do(&mut self, f: impl FnOnce(&mut Player) -> PlayerEffect) {
        let View::Player(state) = &mut self.view else {
            return;
        };
        let effect = f(&mut state.player);
        self.apply_player_effect(effect);
    }

    /// Carries out what the player decided. Apart from [`Ui::player_do`], which is generic and
    /// cannot call itself.
    fn apply_player_effect(&mut self, effect: PlayerEffect) {
        self.run_player_effect(effect);
        self.sync_countdown();
    }

    fn run_player_effect(&mut self, effect: PlayerEffect) {
        self.restart_notice_timer();
        match effect {
            PlayerEffect::None => {}
            PlayerEffect::OpenSchedule(channel) => self.open_schedule(channel),
            PlayerEffect::OpenGrid => self.open_grid(),
            PlayerEffect::ShowProgramme => {
                let behind = self.playback.session.behind().as_secs();
                self.show_programme(i64::try_from(behind).unwrap_or(0));
            }
            PlayerEffect::Seek(direction) => {
                let (commands, outcome) = self.playback.session.seek(direction);
                self.run_commands(commands);
                let View::Player(state) = &mut self.view else {
                    return;
                };
                let effect = state.player.sought(outcome);
                self.apply_player_effect(effect);
            }
            PlayerEffect::Step { direction, on_bar } => {
                let repeat = self.playback.key_repeat;
                let commands = self.playback.session.step(direction, repeat, on_bar);
                if on_bar {
                    self.restart_overlay_timer();
                }
                self.jump(commands);
            }
            PlayerEffect::Jump(direction) => {
                let mut commands = self.playback.session.step(direction, false, false);
                commands.extend(self.playback.session.release(false));
                self.restart_overlay_timer();
                self.jump(commands);
            }
            PlayerEffect::Commit => {
                let commands = self.playback.session.commit();
                self.restart_overlay_timer();
                self.jump(commands);
            }
            PlayerEffect::CancelSeek => {
                self.playback.session.cancel_seek();
                self.restart_overlay_timer();
                self.session_changed();
            }
            PlayerEffect::SeekTo(ms) => {
                let commands = self.playback.session.seek_to(ms);
                self.restart_overlay_timer();
                self.jump(commands);
            }
            PlayerEffect::TogglePause => {
                let (commands, outcome) = self.playback.session.toggle_pause();
                self.run_commands(commands);
                let View::Player(state) = &mut self.view else {
                    return;
                };
                let effect = state.player.pause_changed(outcome);
                self.apply_player_effect(effect);
                if matches!(outcome, PauseOutcome::Resumed(_)) {
                    self.restart_overlay_timer();
                } else {
                    self.save_progress_now();
                    self.services.sharing.sync_now();
                }
            }
            PlayerEffect::SelectAudio(id) => self.choose_track(TrackKind::Audio, Some(id)),
            PlayerEffect::SelectSubtitles(id) => self.choose_track(TrackKind::Subtitle, id),
            PlayerEffect::SetStats(enabled) => {
                self.playback.set_stats(enabled);
                self.present_player();
            }
            PlayerEffect::SetMuted(muted) => {
                self.playback.muted = muted;
                if let Some(engine) = self.playback.engine.as_mut() {
                    engine.set_muted(muted);
                }
                self.present_player();
            }
            PlayerEffect::Changed => self.present_player(),
            PlayerEffect::Play(channel) => self.start_channel(channel),
            PlayerEffect::SeeAgain => {
                self.progress.start_over();
                let View::Player(state) = &self.view else {
                    return;
                };
                self.start_channel(state.player.channel());
            }
            PlayerEffect::Retry => {
                let commands = self.playback.session.retry();
                self.run_commands(commands);
                self.session_changed();
                self.watch_opening();
                self.restart_overlay_timer();
            }
            PlayerEffect::StartOver => {
                let playing =
                    matches!(self.playback.session.state(), PlaybackState::Playing { .. });
                let commands = self.playback.session.start_over();
                self.restart_overlay_timer();
                if playing {
                    self.jump(commands);
                } else {
                    self.run_commands(commands);
                    self.session_changed();
                    self.watch_opening();
                }
            }
            PlayerEffect::OverlayShown => {
                self.present_player();
                self.restart_overlay_timer();
            }
            PlayerEffect::DigitTyped => {
                self.present_player();
                self.restart_overlay_timer();
                self.playback.digit_timer.start(
                    slint::TimerMode::SingleShot,
                    DIGIT_TIMEOUT,
                    || {
                        with_ui(|ui| ui.player_do(Player::commit_digits));
                    },
                );
            }
            PlayerEffect::CommitNumber(number) => {
                self.playback.digit_timer.stop();
                self.jump_to_number(number);
            }
            PlayerEffect::ToggleFavorite(channel) => {
                let View::Player(state) = &self.view else {
                    return;
                };
                if let Some(c) = state.snapshot.channel(channel) {
                    let (key, name) = (c.key.clone(), c.name.clone());
                    self.toggle_favorite(key, &name);
                    self.present_player();
                }
            }
            PlayerEffect::ToggleFullscreen => self.toggle_fullscreen(),
            PlayerEffect::OpenSideList => self.open_side_list(),
            PlayerEffect::CloseSideList => self.close_side_list(),
            PlayerEffect::Side(action) => self.side_list_do(action),
            PlayerEffect::Back(channel) => self.leave_player(channel),
        }
    }

    /// The user picked a track: it is used and remembered for the channel.
    fn choose_track(&mut self, kind: TrackKind, id: Option<i64>) {
        let View::Player(state) = &self.view else {
            return;
        };
        let track = id.and_then(|id| {
            state
                .player
                .tracks()
                .iter()
                .find(|t| t.kind == kind && t.id == id)
        });
        let commands = match (kind, track) {
            (TrackKind::Audio, Some(track)) => self.playback.session.select_audio(track),
            (TrackKind::Audio, None) => Vec::new(),
            (TrackKind::Subtitle, track) => self.playback.session.select_subtitles(track),
        };
        if !commands.is_empty()
            && let Some(channel) = state.snapshot.channel(state.player.channel())
            && let Some(choice) = self.playback.session.choice()
            && let Err(err) =
                self.services
                    .store
                    .set_track_choice(state.playlist, &channel.key, choice)
        {
            log::warn!("could not remember the chosen track: {err}");
        }
        self.run_commands(commands);
        self.present_player();
    }

    /// An action for the list over the video.
    fn side_list_do(&mut self, action: Action) {
        let mut exit = false;
        self.browse_select(|b| {
            let effect = b.apply(action);
            exit = effect == BrowseEffect::Exit;
            effect
        });
        if exit {
            self.player_do(Player::close_side_list);
        }
    }

    /// Gives a notice that has just appeared its time on screen.
    fn restart_notice_timer(&mut self) {
        let View::Player(state) = &mut self.view else {
            return;
        };
        if state.player.take_new_notice() {
            let time = match state.player.notice() {
                Some(PlayerNotice::ContinuesAt { .. }) => OFFER_TIMEOUT,
                _ => NOTICE_TIMEOUT,
            };
            self.playback
                .notice_timer
                .start(slint::TimerMode::SingleShot, time, || {
                    with_ui(|ui| ui.player_do(Player::dismiss_notice))
                });
        }
    }

    /// FR-016: the number is looked up in the playing snapshot, without hidden groups.
    fn jump_to_number(&mut self, number: u32) {
        let hidden = self
            .browse
            .as_ref()
            .map(|s| s.browse.hidden().clone())
            .unwrap_or_default();
        let View::Player(state) = &mut self.view else {
            return;
        };
        let found = Navigator::new(Arc::clone(&state.snapshot), &hidden).by_number(number);
        let effect = match found {
            Some(channel) => {
                let zap = state
                    .snapshot
                    .channel(channel)
                    .and_then(|c| state.snapshot.groups.get(c.group as usize))
                    .map(|g| g.channel_range.clone().collect())
                    .unwrap_or_default();
                state.player.jump(zap, channel)
            }
            None => state.player.not_found_number(number),
        };
        self.player_do(|_| effect);
    }

    pub(super) fn toggle_fullscreen(&self) {
        if let Some(app) = self.window() {
            let window = app.window();
            window.set_fullscreen(!window.is_fullscreen());
        }
    }

    /// Stops playback and goes back with `channel` focused (FR-018); pending reconnections are
    /// cancelled at once (FR-020).
    fn leave_player(&mut self, channel: u32) {
        let View::Player(state) = &self.view else {
            return;
        };
        let back_to_search = state.back_to_search;
        let folder = state.folder;
        let was_fullscreen = state.was_fullscreen;
        let key = state.snapshot.channel(channel).map(|c| c.key.clone());
        self.close_card();
        let commands = self.playback.session.stop();
        self.run_commands(commands);
        self.playback.session_timer.stop();
        self.playback.slow_timer.stop();
        self.playback.overlay_timer.stop();
        self.playback.digit_timer.stop();
        self.playback.notice_timer.stop();
        self.playback.set_stats(false);
        self.playback.set_video(false);
        // The window goes back to what it was before the channel.
        if !was_fullscreen && let Some(app) = self.window() {
            app.window().set_fullscreen(false);
        }
        self.view = View::Browse;
        self.set_screen(Screen::Browse);
        // Where it was left, for the other devices.
        self.services.sharing.sync_now();
        // Deleted from another device while it was playing.
        if self.sharing_state.removed_shown {
            self.drop_removed_list();
            return;
        }
        if let Some(state) = self.browse.as_mut() {
            state.browse.leave_side();
        }
        // The browse snapshot may have been refreshed meanwhile: find the channel again.
        let current = key.and_then(|key| {
            let state = self.browse.as_ref()?;
            identity::resolve(state.browse.snapshot(), &key)
        });
        if let Some(channel) = current {
            self.browse_select(|b| match folder {
                Some(folder) => b.return_to_in(folder, channel),
                None => b.return_to(channel),
            });
        } else {
            self.browse_select(|_| BrowseEffect::Changed);
        }
        if back_to_search {
            self.open_search();
        }
    }

    /// Stops playback without leaving the current view (the playlist was deleted or replaced).
    pub(super) fn stop_playback(&mut self) {
        if let View::Player(state) = &self.view {
            let channel = state.player.channel();
            self.leave_player(channel);
        }
    }

    /// How keys are read by the player, if it is on screen.
    pub(super) fn player_input_context(&self) -> Option<InputContext> {
        match &self.view {
            View::Player(state) => Some(state.player.input_context()),
            _ => None,
        }
    }
}

/// Connects the player view's pointer callbacks.
pub(super) fn connect(app: &AppWindow) {
    let bridge = app.global::<PlayerBridge>();
    bridge.on_control_clicked(|row, column| {
        let at = |i: i32| usize::try_from(i).unwrap_or(0);
        with_ui(|ui| ui.player_do(|p| p.press_control(at(row), at(column))));
    });
    bridge.on_keypad_clicked(|i| {
        with_ui(|ui| ui.player_do(|p| p.press_key(usize::try_from(i).unwrap_or(0))));
    });
    bridge.on_pointer_moved(|| with_ui(|ui| ui.player_do(Player::show_overlay)));
    bridge.on_menu_clicked(|i| {
        with_ui(|ui| ui.player_do(|p| p.choose(usize::try_from(i).unwrap_or(0))));
    });
    bridge.on_close_menu(|| with_ui(|ui| ui.player_do(Player::close_menu)));
    bridge.on_close_side_list(|| with_ui(|ui| ui.player_do(Player::close_side_list)));
    bridge.on_clicked(|| with_ui(|ui| ui.player_do(Player::toggle_overlay)));
    bridge.on_double_clicked(|| with_ui(|ui| ui.toggle_fullscreen()));
    bridge.on_end_clicked(|index| {
        let index = usize::try_from(index).unwrap_or(0);
        with_ui(|ui| ui.player_do(|p| p.choose_end(index)));
    });
    bridge.on_wheel(|down| with_ui(|ui| ui.player_do(|p| p.wheel(down))));
    bridge.on_seek(|fraction| with_ui(|ui| ui.player_do(|p| p.point(fraction))));
    // Asked while dragging, maybe in the middle of an update: it only reads the bridge.
    let weak = app.as_weak();
    bridge.on_time_at(move |fraction| {
        let duration = weak
            .upgrade()
            .map_or(0, |app| app.global::<PlayerBridge>().get_duration_ms());
        let ms = f64::from(duration) * f64::from(fraction.clamp(0.0, 1.0));
        #[allow(clippy::cast_possible_truncation)]
        present::clock_time(ms as i64).into()
    });
    bridge.on_retry(|| with_ui(|ui| ui.player_do(|_| PlayerEffect::Retry)));
    bridge.on_start_over(|| with_ui(|ui| ui.player_do(|_| PlayerEffect::StartOver)));
    bridge.on_offer_clicked(|i| {
        with_ui(|ui| ui.player_do(|p| p.choose_offer(usize::try_from(i).unwrap_or(0))));
    });
    bridge.on_next(|| with_ui(|ui| ui.player_do(|p| p.step(1))));
    bridge.on_back(|| {
        with_ui(|ui| ui.player_do(|p| PlayerEffect::Back(p.channel())));
    });
}
