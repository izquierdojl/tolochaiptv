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
