//! T066 — playback session state machine (contracts/player-engine.md; data-model.md
//! "Reproducción"; FR-017, FR-019, FR-020, FR-022a).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::time::Duration;

use tolocha_core::model::Channel;
use tolocha_core::playback::{
    Command, EngineError, EngineEvent, FailReason, Headers, PauseOutcome, PlaybackEvent,
    PlaybackState, Seek, SeekOutcome, Session,
};
use tolocha_core::ports::Clock;
use tolocha_core::progress::{Progress, ProgressState, ProgressUpdate};
use tolocha_core::testing::FakeClock;
use tolocha_core::timeshift::Window;
use tolocha_core::tracks::{SubtitleChoice, Track, TrackChoice, TrackKind};
use tolocha_core::video::{Direction, Media};

const LIST: &str = "#EXTM3U
#EXTINF:-1,Uno
http://e/1.ts
#EXTINF:-1,Dos
https://e/2.m3u8
#EXTINF:-1,Radar
rtsp://e/3
";

fn channels() -> Vec<Channel> {
    tolocha_core::m3u::parse(LIST.as_bytes()).unwrap().channels
}

fn session() -> (Session, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::new(tolocha_core::model::Timestamp(0)));
    let session = Session::new(clock.clone(), "TolochaIPTV/test");
    (session, clock)
}

fn first_frame() -> EngineEvent {
    EngineEvent::FirstFrame {
        elapsed: Duration::from_millis(800),
    }
}

fn plays(commands: &[Command]) -> usize {
    commands
        .iter()
        .filter(|c| matches!(c, Command::Play(_)))
        .count()
}

#[test]
fn opening_then_playing_on_first_frame_emits_played_once() {
    let (mut s, _clock) = session();
    let ch = &channels()[0];
    let cmds = s.play(ch, &Headers::default());
    assert_eq!(plays(&cmds), 1);
    let Command::Play(req) = &cmds[0] else {
        panic!()
    };
    assert_eq!(req.url.expose(), "http://e/1.ts");
    assert_eq!(req.user_agent.as_deref(), Some("TolochaIPTV/test"));
    assert!(matches!(s.state(), PlaybackState::Opening { .. }));

    let (cmds, event) = s.on_event(first_frame());
    assert!(cmds.is_empty());
    assert!(matches!(event, Some(PlaybackEvent::Played { .. })));
    assert!(matches!(s.state(), PlaybackState::Playing { .. }));
    let (_, again) = s.on_event(first_frame());
    assert_eq!(again, None, "Played is emitted once per play");
}

#[test]
fn ten_seconds_without_image_fails_with_timeout() {
    let (mut s, clock) = session();
    s.play(&channels()[0], &Headers::default());
    clock.advance(Duration::from_millis(9_999));
    assert!(s.tick().is_empty());
    clock.advance(Duration::from_millis(1));
    let cmds = s.tick();
    assert_eq!(cmds, [Command::Stop]);
    assert!(matches!(
        s.state(),
        PlaybackState::Failed {
            reason: FailReason::Timeout,
            ..
        }
    ));
}

#[test]
fn engine_error_while_opening_fails_without_retrying() {
    let (mut s, _clock) = session();
    s.play(&channels()[0], &Headers::default());
    let (cmds, _) = s.on_event(EngineEvent::Failed(EngineError::Http(404)));
    assert!(cmds.is_empty());
    assert!(matches!(
        s.state(),
        PlaybackState::Failed {
            reason: FailReason::Http(404),
            ..
        }
    ));
}

#[test]
fn stream_lost_reconnects_after_1_2_4_seconds_then_fails() {
    let (mut s, clock) = session();
    s.play(&channels()[0], &Headers::default());
    s.on_event(first_frame());
    s.on_event(EngineEvent::StreamLost);
    for (attempt, wait) in [(1u8, 1000u64), (2, 2000), (3, 4000)] {
        assert!(
            matches!(s.state(), PlaybackState::Reconnecting { attempt: a, .. } if *a == attempt),
            "{:?}",
            s.state()
        );
        clock.advance(Duration::from_millis(wait - 1));
        assert!(s.tick().is_empty(), "waits {wait} ms");
        clock.advance(Duration::from_millis(1));
        assert_eq!(plays(&s.tick()), 1, "attempt {attempt}");
        s.on_event(EngineEvent::StreamLost);
    }
    assert!(matches!(
        s.state(),
        PlaybackState::Failed {
            reason: FailReason::Network,
            ..
        }
    ));
}

#[test]
fn reconnection_recovers_without_a_new_played_event() {
    let (mut s, clock) = session();
    s.play(&channels()[0], &Headers::default());
    s.on_event(first_frame());
    s.on_event(EngineEvent::StreamLost);
    clock.advance(Duration::from_secs(1));
    s.tick();
    let (_, event) = s.on_event(first_frame());
    assert_eq!(event, None);
    assert!(matches!(s.state(), PlaybackState::Playing { .. }));
}

#[test]
fn a_new_play_cancels_pending_timers() {
    let (mut s, clock) = session();
    let chs = channels();
    s.play(&chs[0], &Headers::default());
    s.on_event(first_frame());
    s.on_event(EngineEvent::StreamLost);
    let cmds = s.play(&chs[1], &Headers::default());
    assert_eq!(plays(&cmds), 1);
    assert!(matches!(s.state(), PlaybackState::Opening { channel } if *channel == chs[1].index));
    clock.advance(Duration::from_secs(5));
    assert!(s.tick().is_empty(), "the old reconnection timer is gone");
    let cmds = s.stop();
    assert_eq!(cmds, [Command::Stop]);
    clock.advance(Duration::from_secs(20));
    assert!(s.tick().is_empty(), "stop cancels the opening timeout");
    assert_eq!(*s.state(), PlaybackState::Stopped);
}

#[test]
fn unsupported_protocol_fails_without_calling_play() {
    let (mut s, _clock) = session();
    let cmds = s.play(&channels()[2], &Headers::default());
    assert_eq!(plays(&cmds), 0);
    assert!(matches!(
        s.state(),
        PlaybackState::Failed {
            reason: FailReason::UnsupportedFormat,
            ..
        }
    ));
}

#[test]
fn retry_reopens_the_failed_channel() {
    let (mut s, clock) = session();
    let ch = &channels()[1];
    s.play(ch, &Headers::default());
    clock.advance(Duration::from_secs(10));
    s.tick();
    let cmds = s.retry();
    assert_eq!(plays(&cmds), 1);
    assert!(matches!(s.state(), PlaybackState::Opening { channel } if *channel == ch.index));
    assert!(s.next_deadline().is_some());
    let _ = clock.monotonic();
}

// --- Pause and jumps (specification 003, US3) ---

fn buffer(start: i64, position: i64, end: i64) -> EngineEvent {
    EngineEvent::Buffer(Window {
        start_ms: start * 1000,
        position_ms: position * 1000,
        end_ms: end * 1000,
    })
}

/// Playing for a while, with 40 s behind the position and 3 s ahead.
fn watching() -> (Session, Arc<FakeClock>) {
    let (mut s, clock) = session();
    s.play(&channels()[0], &Headers::default());
    s.on_event(first_frame());
    s.on_event(buffer(0, 40, 43));
    (s, clock)
}

#[test]
fn seeking_moves_and_reports_the_delay() {
    let (mut s, _clock) = watching();
    let (cmds, outcome) = s.seek(Seek::Back);
    assert_eq!(cmds, [Command::SeekBy(-5000)]);
    assert_eq!(outcome, SeekOutcome::Moved(Duration::from_secs(5)));
    let (cmds, outcome) = s.seek(Seek::Forward);
    assert_eq!(cmds, [Command::SeekBy(5000)]);
    assert_eq!(outcome, SeekOutcome::Moved(Duration::ZERO));
    let (cmds, outcome) = s.seek(Seek::Forward);
    assert!(cmds.is_empty());
    assert_eq!(outcome, SeekOutcome::Limit(Duration::ZERO));
}

#[test]
fn pausing_and_resuming() {
    let (mut s, clock) = watching();
    assert_eq!(
        s.toggle_pause(),
        (vec![Command::Pause(true)], PauseOutcome::Paused)
    );
    clock.advance(Duration::from_secs(8));
    assert_eq!(
        s.toggle_pause(),
        (
            vec![Command::Pause(false)],
            PauseOutcome::Resumed(Duration::from_secs(8))
        )
    );
}

#[test]
fn a_full_buffer_resumes_the_pause() {
    let (mut s, clock) = watching();
    s.toggle_pause();
    clock.advance(Duration::from_secs(30));
    let (cmds, event) = s.on_event(EngineEvent::BufferFull);
    assert_eq!(cmds, [Command::Pause(false)]);
    assert_eq!(
        event,
        Some(PlaybackEvent::ResumedByFullBuffer {
            behind: Duration::from_secs(30)
        })
    );
    assert_eq!(s.on_event(EngineEvent::BufferFull), (Vec::new(), None));
}

#[test]
fn nothing_to_pause_or_seek_unless_playing() {
    let (mut s, clock) = session();
    s.play(&channels()[0], &Headers::default());
    assert_eq!(s.seek(Seek::Back), (Vec::new(), SeekOutcome::Unavailable));
    assert_eq!(s.toggle_pause(), (Vec::new(), PauseOutcome::Unavailable));
    clock.advance(Duration::from_secs(10));
    s.tick();
    assert_eq!(s.seek(Seek::Back), (Vec::new(), SeekOutcome::Unavailable));
}

#[test]
fn another_channel_and_a_reconnection_start_live_and_running() {
    let (mut s, clock) = watching();
    s.seek(Seek::Back);
    s.toggle_pause();
    s.play(&channels()[1], &Headers::default());
    s.on_event(first_frame());
    assert_eq!(s.seek(Seek::Forward).1, SeekOutcome::Limit(Duration::ZERO));
    assert_eq!(s.toggle_pause().1, PauseOutcome::Paused);

    s.on_event(EngineEvent::StreamLost);
    clock.advance(Duration::from_secs(1));
    assert_eq!(plays(&s.tick()), 1, "the error path is unchanged");
    s.on_event(first_frame());
    s.on_event(buffer(0, 40, 43));
    assert_eq!(
        s.toggle_pause().1,
        PauseOutcome::Paused,
        "not paused before"
    );
}

// --- Tracks (specification 003, US4 and US5) ---

fn track(id: i64, kind: TrackKind, ordinal: u32, language: &str, selected: bool) -> Track {
    Track {
        id,
        kind,
        ordinal,
        language: Some(language.to_owned()),
        title: None,
        selected,
    }
}

/// Spanish and English audio, one subtitle; `audio` is the id that sounds.
fn tracks(audio: i64) -> Vec<Track> {
    vec![
        track(1, TrackKind::Audio, 1, "spa", audio == 1),
        track(2, TrackKind::Audio, 2, "eng", audio == 2),
        track(1, TrackKind::Subtitle, 1, "spa", false),
    ]
}

fn english_and_subtitles() -> TrackChoice {
    TrackChoice {
        audio: Some(tracks(2)[1].reference()),
        subtitles: Some(SubtitleChoice::Track(tracks(2)[2].reference())),
    }
}

fn open_with(choice: TrackChoice) -> (Session, Arc<FakeClock>) {
    let (mut s, clock) = session();
    let cmds = s.play_with_tracks(&channels()[0], &Headers::default(), choice.clone());
    let Command::Play(request) = &cmds[0] else {
        panic!()
    };
    assert_eq!(request.tracks, choice, "the engine opens with it");
    s.on_event(first_frame());
    (s, clock)
}

#[test]
fn the_remembered_tracks_are_applied_once_they_are_known() {
    let (mut s, _clock) = open_with(english_and_subtitles());
    let (cmds, _) = s.on_event(EngineEvent::Tracks(tracks(1)));
    assert_eq!(
        cmds,
        [
            Command::SelectAudio(Some(2)),
            Command::SelectSubtitles(Some(1))
        ]
    );
    assert_eq!(s.on_event(EngineEvent::Tracks(tracks(2))).0, []);
    assert_eq!(
        s.on_event(EngineEvent::Tracks(tracks(1))).0,
        [],
        "only once"
    );
}

#[test]
fn a_remembered_audio_that_is_gone_falls_back_to_the_default() {
    let mut choice = english_and_subtitles();
    choice.subtitles = Some(SubtitleChoice::Off);
    let (mut s, _clock) = open_with(choice);
    let french = vec![track(1, TrackKind::Audio, 1, "fra", false)];
    assert_eq!(
        s.on_event(EngineEvent::Tracks(french)).0,
        [Command::SelectAudio(None)]
    );
}

#[test]
fn choosing_audio_returns_to_live_and_survives_a_reconnection() {
    let (mut s, clock) = open_with(TrackChoice::default());
    s.on_event(EngineEvent::Tracks(tracks(1)));
    s.on_event(buffer(0, 40, 43));
    s.seek(Seek::Back);
    s.toggle_pause();
    assert_eq!(
        s.select_audio(&tracks(1)[1]),
        [Command::SelectAudio(Some(2)), Command::Pause(false)]
    );
    assert_eq!(s.seek(Seek::Back).1, SeekOutcome::Limit(Duration::ZERO));
    assert_eq!(
        s.select_subtitles(Some(&tracks(1)[2])),
        [Command::SelectSubtitles(Some(1))]
    );
    s.on_event(EngineEvent::StreamLost);
    clock.advance(Duration::from_secs(1));
    let cmds = s.tick();
    let Command::Play(request) = &cmds[0] else {
        panic!()
    };
    assert_eq!(request.tracks, english_and_subtitles());
    assert_eq!(s.choice(), Some(&english_and_subtitles()));
    s.on_event(first_frame());
    assert_eq!(
        s.on_event(EngineEvent::Tracks(tracks(2))).0,
        [Command::SelectSubtitles(Some(1))],
        "applied again after reconnecting"
    );
}

#[test]
fn subtitles_can_be_turned_off() {
    let (mut s, _clock) = open_with(TrackChoice::default());
    assert_eq!(s.select_subtitles(None), [Command::SelectSubtitles(None)]);
    assert_eq!(s.choice().unwrap().subtitles, Some(SubtitleChoice::Off));
}

/// Nothing can be jumped to for a moment after a full buffer drops its beginning.
#[test]
fn a_jump_that_cannot_be_made_is_not_counted() {
    let (mut s, _clock) = watching();
    s.seek(Seek::Back);
    s.on_event(buffer(35, 35, 35));
    assert_eq!(
        s.seek(Seek::Forward),
        (Vec::new(), SeekOutcome::Unavailable)
    );
    s.on_event(buffer(20, 36, 50));
    assert_eq!(s.seek(Seek::Forward).1, SeekOutcome::Moved(Duration::ZERO));
}

#[test]
fn a_jump_the_engine_could_not_make_is_undone() {
    let (mut s, _clock) = watching();
    s.seek(Seek::Back);
    s.seek(Seek::Back);
    s.seek(Seek::Forward);
    assert_eq!(s.behind(), Duration::from_secs(5));
    let (commands, fact) = s.on_event(EngineEvent::JumpIgnored(5000));
    assert!(commands.is_empty());
    assert_eq!(fact, Some(PlaybackEvent::JumpIgnored));
    assert_eq!(s.behind(), Duration::from_secs(10));
    s.on_event(EngineEvent::JumpIgnored(-5000));
    assert_eq!(s.behind(), Duration::from_secs(5));
}

#[test]
fn the_screen_stays_on_only_while_a_channel_plays() {
    let (mut s, _clock) = watching();
    assert!(s.needs_screen());
    s.toggle_pause();
    assert!(!s.needs_screen(), "paused");
    s.toggle_pause();
    assert!(s.needs_screen());
    s.on_event(EngineEvent::Failed(EngineError::Network));
    assert!(s.needs_screen(), "{:?}", s.state());
    s.stop();
    assert!(!s.needs_screen(), "stopped");
}

// Specification 004: films and episodes (research.md R-43 and R-46).

const HOUR_TENTH: i64 = 600_000;

fn video(seekable: bool) -> EngineEvent {
    EngineEvent::Media(Media::Video {
        duration_ms: HOUR_TENTH,
        seekable,
    })
}

fn at(position_ms: i64) -> EngineEvent {
    EngineEvent::Buffer(Window {
        start_ms: position_ms,
        position_ms,
        end_ms: position_ms + 30_000,
    })
}

fn watching_video(seekable: bool) -> (Session, Arc<FakeClock>) {
    let (mut s, clock) = session();
    s.play(&channels()[0], &Headers::default());
    s.on_event(video(seekable));
    s.on_event(first_frame());
    s.on_event(at(100_000));
    (s, clock)
}

fn attempt(s: &Session) -> u8 {
    match s.state() {
        PlaybackState::Reconnecting { attempt, .. } => *attempt,
        other => panic!("not reconnecting: {other:?}"),
    }
}

/// Waits for the reconnection and gets the picture back; returns where it was reopened.
fn reopen(s: &mut Session, clock: &FakeClock) -> Option<i64> {
    clock.advance(Duration::from_secs(4));
    let commands = s.tick();
    let [Command::Play(request)] = commands.as_slice() else {
        panic!("no reopening: {commands:?}")
    };
    let start = request.start_ms;
    s.on_event(video(true));
    s.on_event(first_frame());
    start
}

fn ended(position_ms: i64) -> EngineEvent {
    EngineEvent::Ended { position_ms }
}

#[test]
fn the_end_of_a_video_is_not_a_failure() {
    let (mut s, _clock) = watching_video(true);
    let (commands, fact) = s.on_event(ended(HOUR_TENTH - 5_000));
    assert!(commands.is_empty(), "{commands:?}");
    assert_eq!(fact, Some(PlaybackEvent::Finished));
    assert!(matches!(s.state(), PlaybackState::Ended { .. }));
    assert!(!s.needs_screen(), "FR-020");
    assert_eq!(s.next_deadline(), None);
}

#[test]
fn a_cut_in_the_middle_reconnects_where_it_was() {
    let (mut s, clock) = watching_video(true);
    let (commands, fact) = s.on_event(ended(200_000));
    assert!(commands.is_empty());
    assert_eq!(fact, None);
    assert_eq!(attempt(&s), 1);
    assert!(s.needs_screen());
    assert_eq!(reopen(&mut s, &clock), Some(200_000));
    assert!(matches!(s.state(), PlaybackState::Playing { .. }));
}

#[test]
fn a_network_error_in_a_video_reconnects_at_the_last_position() {
    let (mut s, clock) = watching_video(true);
    s.on_event(EngineEvent::Failed(EngineError::Network));
    assert_eq!(attempt(&s), 1);
    assert_eq!(reopen(&mut s, &clock), Some(100_000));
}

#[test]
fn a_second_cut_without_progress_is_the_next_attempt_and_not_the_end() {
    let (mut s, clock) = watching_video(true);
    s.on_event(ended(200_000));
    reopen(&mut s, &clock);
    s.on_event(at(203_000));
    let (_, fact) = s.on_event(ended(203_000));
    assert_eq!(fact, None);
    assert_eq!(attempt(&s), 2, "playing again does not reset the count");
}

#[test]
fn going_well_past_the_cut_resets_the_attempts() {
    let (mut s, clock) = watching_video(true);
    s.on_event(ended(200_000));
    reopen(&mut s, &clock);
    s.on_event(at(206_000));
    s.on_event(ended(207_000));
    assert_eq!(attempt(&s), 1);
}

#[test]
fn three_attempts_without_progress_are_an_error() {
    let (mut s, clock) = watching_video(true);
    let mut opened = 0;
    for _ in 0..3 {
        s.on_event(ended(300_000));
        reopen(&mut s, &clock);
        opened += 1;
    }
    let (commands, fact) = s.on_event(ended(300_000));
    assert_eq!(commands, [Command::Stop]);
    assert_eq!(fact, None, "not the end: nothing is marked nor chained");
    assert_eq!(opened, 3, "an incomplete file cannot loop");
    assert!(matches!(
        s.state(),
        PlaybackState::Failed {
            reason: FailReason::Network,
            ..
        }
    ));
    // Retry starts over from where it was, with all its attempts.
    let commands = s.retry();
    let [Command::Play(request)] = commands.as_slice() else {
        panic!("{commands:?}")
    };
    assert_eq!(request.start_ms, Some(300_000));
    s.on_event(video(true));
    s.on_event(first_frame());
    s.on_event(ended(300_000));
    assert_eq!(attempt(&s), 1);
}

#[test]
fn attempts_exhausted_past_95_percent_are_the_end() {
    let (mut s, clock) = watching_video(true);
    for _ in 0..3 {
        s.on_event(ended(575_000));
        reopen(&mut s, &clock);
    }
    let (_, fact) = s.on_event(ended(575_000));
    assert_eq!(fact, Some(PlaybackEvent::Finished));
    assert!(matches!(s.state(), PlaybackState::Ended { .. }));
}

#[test]
fn a_reconnection_that_shows_no_picture_counts_too() {
    let (mut s, clock) = watching_video(true);
    s.on_event(ended(200_000));
    clock.advance(Duration::from_secs(1));
    assert_eq!(plays(&s.tick()), 1);
    clock.advance(Duration::from_secs(60));
    s.tick();
    assert_eq!(attempt(&s), 2);
}

#[test]
fn without_seeking_a_cut_is_an_error_and_never_restarts_on_its_own() {
    let (mut s, clock) = watching_video(false);
    let (commands, fact) = s.on_event(ended(200_000));
    assert_eq!(commands, [Command::Stop]);
    assert_eq!(fact, None);
    assert!(matches!(
        s.state(),
        PlaybackState::Failed {
            reason: FailReason::CannotContinue,
            ..
        }
    ));
    clock.advance(Duration::from_secs(30));
    assert!(s.tick().is_empty());
    let commands = s.retry();
    let [Command::Play(request)] = commands.as_slice() else {
        panic!("{commands:?}")
    };
    assert_eq!(request.start_ms, None);
}

#[test]
fn a_new_channel_starts_from_nothing() {
    let (mut s, _clock) = watching_video(true);
    s.on_event(ended(200_000));
    let commands = s.play(&channels()[1], &Headers::default());
    let [Command::Play(request)] = commands.as_slice() else {
        panic!("{commands:?}")
    };
    assert_eq!(request.start_ms, None);
    s.on_event(first_frame());
    s.on_event(EngineEvent::StreamLost);
    assert_eq!(attempt(&s), 1);
}

#[test]
fn on_a_live_channel_the_end_of_the_data_is_a_lost_stream() {
    let (mut s, _clock) = session();
    s.play(&channels()[0], &Headers::default());
    s.on_event(EngineEvent::Media(Media::Live));
    s.on_event(first_frame());
    let (commands, fact) = s.on_event(ended(200_000));
    assert!(commands.is_empty());
    assert_eq!(fact, None);
    assert_eq!(attempt(&s), 1);
}

#[test]
fn errors_past_95_percent_also_report_the_end() {
    let (mut s, clock) = watching_video(true);
    s.on_event(at(575_000));
    for _ in 0..3 {
        s.on_event(EngineEvent::Failed(EngineError::Network));
        reopen(&mut s, &clock);
    }
    let (_, fact) = s.on_event(EngineEvent::Failed(EngineError::Network));
    assert_eq!(fact, Some(PlaybackEvent::Finished));
}

// Specification 004, user story 1: jumping in a video.

fn later(clock: &FakeClock, ms: u64) {
    clock.advance(Duration::from_millis(ms));
}

#[test]
fn a_step_in_a_video_is_an_absolute_jump() {
    let (mut s, _clock) = watching_video(true);
    assert_eq!(
        s.step(Direction::Forward, false, false),
        [Command::SeekTo(110_000)]
    );
    assert_eq!(s.video().unwrap().shown_ms(), 110_000);
    assert!(s.release(false).is_empty());
}

#[test]
fn a_pending_jump_is_made_by_the_tick() {
    let (mut s, clock) = watching_video(true);
    assert!(s.step(Direction::Back, false, true).is_empty());
    assert!(s.next_deadline().is_some());
    later(&clock, 499);
    assert!(s.tick().is_empty());
    later(&clock, 1);
    assert_eq!(s.tick(), [Command::SeekTo(90_000)]);
    assert_eq!(s.next_deadline(), None);
}

#[test]
fn confirming_cancelling_and_pointing() {
    let (mut s, _clock) = watching_video(true);
    s.step(Direction::Forward, false, true);
    assert_eq!(s.commit(), [Command::SeekTo(110_000)]);
    s.on_event(at(110_000));
    later(&_clock, 1_000);
    s.step(Direction::Forward, false, true);
    assert!(s.cancel_seek());
    assert!(!s.cancel_seek());
    assert_eq!(s.video().unwrap().shown_ms(), 110_000);
    assert_eq!(s.seek_to(400_000), [Command::SeekTo(400_000)]);
}

#[test]
fn a_video_pauses_without_limit() {
    let (mut s, clock) = watching_video(true);
    let (commands, _) = s.toggle_pause();
    assert_eq!(commands, [Command::Pause(true)]);
    assert!(!s.needs_screen());
    let (commands, fact) = s.on_event(EngineEvent::BufferFull);
    assert!(commands.is_empty());
    assert_eq!(fact, None);
    later(&clock, 3_600_000);
    assert!(s.tick().is_empty());
    assert_eq!(s.next_deadline(), None);
    assert_eq!(s.step(Direction::Forward, false, false).len(), 1);
    let (commands, _) = s.toggle_pause();
    assert_eq!(commands, [Command::Pause(false)]);
    assert!(s.needs_screen());
}

#[test]
fn an_ignored_jump_in_a_video_without_ranges_is_undone() {
    let (mut s, _clock) = watching_video(false);
    s.seek_to(500_000);
    let (_, fact) = s.on_event(EngineEvent::JumpIgnored(400_000));
    assert_eq!(fact, Some(PlaybackEvent::JumpIgnored));
    assert_eq!(s.video().unwrap().shown_ms(), 100_000);
}

#[test]
fn a_live_channel_keeps_its_jumps() {
    let (mut s, _clock) = watching();
    assert!(s.video().is_none());
    assert!(s.step(Direction::Back, false, false).is_empty());
    assert!(s.seek_to(1_000).is_empty());
    let (commands, _) = s.seek(Seek::Back);
    assert!(matches!(commands.as_slice(), [Command::SeekBy(_)]));
    // And a video does not use them.
    let (mut s, _clock) = watching_video(true);
    assert_eq!(s.seek(Seek::Back).1, SeekOutcome::Unavailable);
}

#[test]
fn nothing_moves_while_a_video_reconnects_or_after_it_stops() {
    let (mut s, _clock) = watching_video(true);
    s.step(Direction::Forward, false, true);
    s.on_event(ended(200_000));
    assert!(s.step(Direction::Forward, false, false).is_empty());
    assert!(s.tick().is_empty());
    s.stop();
    assert!(s.video().is_none());
}

// Specification 004, user story 2: going on where it was left.

fn saved(position_ms: i64) -> Progress {
    Progress {
        key: channels()[0].key.clone(),
        position_ms,
        duration_ms: Some(HOUR_TENTH),
        state: ProgressState::Partial,
    }
}

/// Opens the first channel with what was saved of it.
fn resuming(position_ms: i64, seekable: bool) -> (Session, Arc<FakeClock>, Option<PlaybackEvent>) {
    let (mut s, clock) = session();
    let commands = s.play_entry(
        &channels()[0],
        &Headers::default(),
        TrackChoice::default(),
        Some(saved(position_ms)),
    );
    let [Command::Play(request)] = commands.as_slice() else {
        panic!("{commands:?}")
    };
    assert_eq!(request.start_ms, Some(position_ms));
    let (_, fact) = s.on_event(video(seekable));
    s.on_event(first_frame());
    s.on_event(at(if seekable { position_ms } else { 0 }));
    (s, clock, fact)
}

/// Plays on from `from` and returns what was asked to be saved.
fn watch(s: &mut Session, clock: &FakeClock, from: i64, seconds: i64) -> Vec<ProgressUpdate> {
    let mut updates = Vec::new();
    for half in 1..=seconds * 2 {
        later(clock, 500);
        s.on_event(at(from + half * 500));
        updates.extend(s.take_progress());
    }
    updates
}

fn positions(updates: &[ProgressUpdate]) -> Vec<i64> {
    updates
        .iter()
        .map(|u| match u {
            ProgressUpdate::Save(p) => p.position_ms,
            ProgressUpdate::Delete(_) => -1,
        })
        .collect()
}

#[test]
fn a_video_goes_on_where_it_was_left_and_says_so() {
    let (_, _, fact) = resuming(200_000, true);
    assert_eq!(
        fact,
        Some(PlaybackEvent::Resumed {
            position_ms: 200_000
        })
    );
}

#[test]
fn it_is_saved_while_watching_and_on_pause_jump_change_and_leave() {
    let (mut s, clock) = watching_video(true);
    s.take_progress();
    assert_eq!(
        positions(&watch(&mut s, &clock, 100_000, 45)),
        [130_000, 140_000]
    );
    s.toggle_pause();
    assert_eq!(positions(&s.take_progress()), [145_000]);
    s.toggle_pause();
    s.seek_to(300_000);
    assert_eq!(positions(&s.take_progress()), [300_000]);
    s.on_event(at(300_000));
    s.save_now();
    assert_eq!(positions(&s.take_progress()), [300_000]);
    s.play(&channels()[1], &Headers::default());
    assert_eq!(positions(&s.take_progress()), [300_000], "on changing");
    s.stop();
    assert!(s.take_progress().is_empty());
}

#[test]
fn leaving_saves_and_reaching_the_end_marks_it() {
    let (mut s, clock) = watching_video(true);
    watch(&mut s, &clock, 100_000, 31);
    s.stop();
    assert_eq!(positions(&s.take_progress()), [131_000]);

    let (mut s, clock) = watching_video(true);
    watch(&mut s, &clock, 500_000, 31);
    s.take_progress();
    s.on_event(ended(HOUR_TENTH - 1_000));
    let updates = s.take_progress();
    let [ProgressUpdate::Save(p)] = updates.as_slice() else {
        panic!("{updates:?}")
    };
    assert_eq!((p.state, p.position_ms), (ProgressState::Watched, 0));
}

#[test]
fn a_cut_that_is_not_recovered_keeps_the_position() {
    let (mut s, clock) = watching_video(true);
    watch(&mut s, &clock, 200_000, 31);
    s.take_progress();
    for _ in 0..3 {
        s.on_event(ended(231_000));
        reopen(&mut s, &clock);
    }
    s.on_event(ended(231_000));
    let updates = s.take_progress();
    assert!(
        updates
            .iter()
            .all(|u| matches!(u, ProgressUpdate::Save(p) if p.state == ProgressState::Partial)),
        "{updates:?}"
    );
    let commands = s.retry();
    let [Command::Play(request)] = commands.as_slice() else {
        panic!("{commands:?}")
    };
    assert_eq!(request.start_ms, Some(231_000));
}

#[test]
fn restarting_goes_to_the_beginning() {
    let (mut s, _clock, _) = resuming(200_000, true);
    assert_eq!(s.restart(), [Command::SeekTo(0)]);
}

#[test]
fn a_file_that_changed_starts_over_and_forgets() {
    let (mut s, _clock) = session();
    s.play_entry(
        &channels()[0],
        &Headers::default(),
        TrackChoice::default(),
        Some(saved(200_000)),
    );
    let (commands, fact) = s.on_event(EngineEvent::Media(Media::Video {
        duration_ms: HOUR_TENTH * 2,
        seekable: true,
    }));
    assert_eq!(commands, [Command::SeekTo(0)]);
    assert_eq!(fact, None);
    assert_eq!(
        s.take_progress(),
        [ProgressUpdate::Delete(channels()[0].key.clone())]
    );
}

#[test]
fn what_turns_out_to_be_live_forgets_its_progress() {
    let (mut s, _clock) = session();
    s.play_entry(
        &channels()[0],
        &Headers::default(),
        TrackChoice::default(),
        Some(saved(200_000)),
    );
    let (commands, _) = s.on_event(EngineEvent::Media(Media::Live));
    assert!(commands.is_empty());
    assert_eq!(
        s.take_progress(),
        [ProgressUpdate::Delete(channels()[0].key.clone())]
    );
}

#[test]
fn without_ranges_it_cannot_continue_and_keeps_what_was_saved() {
    let (mut s, clock, fact) = resuming(200_000, false);
    assert_eq!(fact, Some(PlaybackEvent::CannotResume));
    assert!(watch(&mut s, &clock, 0, 60).is_empty());
    s.stop();
    assert!(s.take_progress().is_empty());
}

#[test]
fn nothing_more_is_saved_once_told_so() {
    let (mut s, clock) = watching_video(true);
    s.stop_tracking();
    assert!(watch(&mut s, &clock, 100_000, 60).is_empty());
    s.stop();
    assert!(s.take_progress().is_empty());
}

#[test]
fn a_jump_of_the_user_resets_the_attempts() {
    let (mut s, clock) = watching_video(true);
    for _ in 0..3 {
        s.on_event(ended(300_000));
        reopen(&mut s, &clock);
    }
    s.seek_to(300_000);
    let (commands, _) = s.on_event(ended(300_000));
    assert!(commands.is_empty());
    assert_eq!(attempt(&s), 1);
}

// Specification 005, user story 9: a video may take long to open where it was left.

const FILM: &str = "#EXTM3U
#EXTINF:-1,Film
http://e/movie/1.mp4
";

/// Opens a film left at `position_ms`, on a server that has not answered yet.
fn slow_film(position_ms: i64) -> (Session, Arc<FakeClock>) {
    let film = &tolocha_core::m3u::parse(FILM.as_bytes()).unwrap().channels[0];
    let (mut s, clock) = session();
    let commands = s.play_entry(
        film,
        &Headers::default(),
        TrackChoice::default(),
        Some(Progress {
            key: film.key.clone(),
            ..saved(position_ms)
        }),
    );
    assert!(matches!(commands.as_slice(), [Command::Play(r)] if r.video));
    (s, clock)
}

fn timed_out(s: &Session) -> bool {
    matches!(
        s.state(),
        PlaybackState::Failed {
            reason: FailReason::Timeout,
            ..
        }
    )
}

#[test]
fn a_video_has_a_minute_to_open() {
    let (mut s, clock) = slow_film(200_000);
    clock.advance(Duration::from_millis(59_999));
    assert!(s.tick().is_empty());
    clock.advance(Duration::from_millis(1));
    assert_eq!(s.tick(), [Command::Stop]);
    assert!(timed_out(&s));
    assert!(s.take_progress().is_empty(), "what was saved stays");

    // Again, at the same point and with the same time.
    let commands = s.retry();
    assert!(matches!(commands.as_slice(), [Command::Play(r)] if r.start_ms == Some(200_000)));
    clock.advance(Duration::from_secs(30));
    assert!(s.tick().is_empty());
}

#[test]
fn what_turns_out_to_be_a_video_gets_the_minute_too() {
    let (mut s, clock) = session();
    s.play(&channels()[0], &Headers::default());
    clock.advance(Duration::from_secs(9));
    s.on_event(video(true));
    clock.advance(Duration::from_secs(30));
    assert!(s.tick().is_empty());
}

#[test]
fn a_video_reconnects_with_a_minute_too() {
    let (mut s, clock) = watching_video(true);
    s.on_event(EngineEvent::StreamLost);
    clock.advance(Duration::from_secs(1));
    assert_eq!(plays(&s.tick()), 1);
    clock.advance(Duration::from_secs(30));
    assert!(s.tick().is_empty());
    assert_eq!(attempt(&s), 1);
}

#[test]
fn starting_over_does_not_wait_for_the_old_point() {
    let (mut s, clock) = slow_film(200_000);
    assert!(s.can_start_over());
    clock.advance(Duration::from_secs(20));
    let commands = s.start_over();
    assert!(matches!(commands.as_slice(), [Command::Play(r)] if r.start_ms.is_none()));
    assert!(!s.can_start_over());
    let (commands, fact) = s.on_event(video(true));
    assert!(
        commands.is_empty() && fact.is_none(),
        "{commands:?} {fact:?}"
    );
    s.on_event(first_frame());
    assert!(
        s.take_progress().is_empty(),
        "kept until there is a new one"
    );

    // Also once it failed, and while it plays.
    let (mut s, clock) = slow_film(200_000);
    clock.advance(Duration::from_secs(60));
    s.tick();
    assert!(s.can_start_over());
    assert!(matches!(s.start_over().as_slice(), [Command::Play(r)] if r.start_ms.is_none()));
    let (mut s, _, _) = resuming(200_000, true);
    assert_eq!(s.start_over(), [Command::SeekTo(0)]);
}

#[test]
fn a_live_channel_has_nothing_to_start_over() {
    let (mut s, _) = watching();
    assert!(!s.can_start_over());
    assert!(s.start_over().is_empty());
}
