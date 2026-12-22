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
use tolocha_core::testing::FakeClock;
use tolocha_core::timeshift::Window;
use tolocha_core::tracks::{SubtitleChoice, Track, TrackChoice, TrackKind};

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
