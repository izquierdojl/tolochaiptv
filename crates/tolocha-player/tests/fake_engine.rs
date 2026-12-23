//! The fake engine drives a playback session end to end without video (T066/T071).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::time::Duration;

use tolocha_core::playback::{Command, Headers, PlaybackEvent, PlaybackState, Session};
use tolocha_core::testing::FakeClock;
use tolocha_player::fake::{Call, FakeEngine};
use tolocha_player::{EngineEvent, PlayerEngine};

fn apply(engine: &mut dyn PlayerEngine, commands: Vec<Command>) {
    for command in commands {
        match command {
            Command::Play(request) => engine.play(request).unwrap(),
            Command::Stop => engine.stop(),
            Command::Pause(paused) => engine.set_paused(paused),
            Command::SeekBy(ms) => engine.seek_by(ms),
            Command::SeekTo(ms) => engine.seek_to(ms),
            Command::SelectAudio(id) => engine.select_audio(id),
            Command::SelectSubtitles(id) => engine.select_subtitles(id),
        }
    }
}

#[test]
fn session_and_fake_engine_reach_playing() {
    let snapshot = tolocha_core::m3u::parse(b"#EXTM3U\n#EXTINF:-1,Uno\nhttp://e/1.ts\n").unwrap();
    let clock = Arc::new(FakeClock::new(tolocha_core::model::Timestamp(0)));
    let mut session = Session::new(clock, "UA/1");
    let mut engine = FakeEngine::new();
    let events = engine.events();
    engine.script_on_play(vec![
        EngineEvent::Opening,
        EngineEvent::FirstFrame {
            elapsed: Duration::from_millis(500),
        },
    ]);

    apply(
        &mut engine,
        session.play(&snapshot.channels[0], &Headers::default()),
    );
    let mut played = None;
    while let Ok(event) = events.try_recv() {
        let (commands, fact) = session.on_event(event);
        apply(&mut engine, commands);
        played = played.or(fact);
    }
    assert!(matches!(session.state(), PlaybackState::Playing { .. }));
    assert!(matches!(played, Some(PlaybackEvent::Played { .. })));
    let calls = engine.calls();
    assert_eq!(calls.len(), 1);
    let Call::Play(request) = &calls[0] else {
        panic!()
    };
    assert_eq!(request.user_agent.as_deref(), Some("UA/1"));
}

#[test]
fn mute_is_kept_across_channels() {
    let snapshot = tolocha_core::m3u::parse(b"#EXTM3U\n#EXTINF:-1,Uno\nhttp://e/1.ts\n").unwrap();
    let clock = Arc::new(FakeClock::new(tolocha_core::model::Timestamp(0)));
    let mut session = Session::new(clock, "UA/1");
    let mut engine = FakeEngine::new();
    assert!(!engine.muted());
    engine.set_muted(true);
    apply(
        &mut engine,
        session.play(&snapshot.channels[0], &Headers::default()),
    );
    assert!(engine.muted());
}

#[test]
fn jumps_in_a_video_are_recorded() {
    let mut engine = FakeEngine::new();
    apply(&mut engine, vec![Command::SeekTo(90_000)]);
    assert_eq!(engine.calls(), [Call::SeekTo(90_000)]);
}
