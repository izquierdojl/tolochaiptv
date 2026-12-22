//! The libmpv engine against local sources (no network): a synthetic lavfi clip and a closed
//! port. Without a video surface, `FirstFrame` is published on mpv's playback restart.
#![cfg(feature = "mpv")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use tolocha_core::model::StreamProtocol;
use tolocha_core::redact::SecretUrl;
use tolocha_player::mpv::MpvEngine;
use tolocha_player::{EngineError, EngineEvent, PlayRequest, PlayerEngine};

fn request(url: &str) -> PlayRequest {
    PlayRequest {
        url: SecretUrl::new(url),
        protocol: StreamProtocol::Http,
        user_agent: Some("TolochaIPTV-test, with comma".into()),
        referrer: None,
    }
}

/// Events until `done` matches one, or 10 s.
fn until(rx: &Receiver<EngineEvent>, done: impl Fn(&EngineEvent) -> bool) -> Vec<EngineEvent> {
    within(rx, Duration::from_secs(10), done)
}

fn within(
    rx: &Receiver<EngineEvent>,
    limit: Duration,
    done: impl Fn(&EngineEvent) -> bool,
) -> Vec<EngineEvent> {
    let deadline = Instant::now() + limit;
    let mut seen = Vec::new();
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(event) => {
                let stop = done(&event);
                seen.push(event);
                if stop {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    seen
}

#[test]
fn plays_fails_and_replaces() {
    let mut engine = MpvEngine::headless().expect("libmpv starts");
    let rx = engine.events();

    engine
        .play(request(
            "av://lavfi:testsrc=size=320x240:rate=25:duration=30",
        ))
        .unwrap();
    let seen = until(&rx, |e| matches!(e, EngineEvent::FirstFrame { .. }));
    assert!(
        matches!(seen.first(), Some(EngineEvent::Opening)),
        "{seen:?}"
    );
    assert!(
        matches!(seen.last(), Some(EngineEvent::FirstFrame { elapsed }) if *elapsed < Duration::from_secs(5)),
        "{seen:?}"
    );

    // Replacing the stream: the stop of the old one is not reported, the new one fails.
    engine.play(request("http://127.0.0.1:9/none.ts")).unwrap();
    let seen = until(&rx, |e| matches!(e, EngineEvent::Failed(_)));
    assert!(!seen.contains(&EngineEvent::StreamLost), "{seen:?}");
    assert_eq!(
        seen.last(),
        Some(&EngineEvent::Failed(EngineError::Network)),
        "{seen:?}"
    );

    // A short clip that ends is a lost live stream (FR-020).
    engine
        .play(request(
            "av://lavfi:testsrc=size=320x240:rate=25:duration=1",
        ))
        .unwrap();
    let seen = until(&rx, |e| matches!(e, EngineEvent::StreamLost));
    assert_eq!(seen.last(), Some(&EngineEvent::StreamLost), "{seen:?}");

    engine.stop();
    let seen = within(&rx, Duration::from_secs(1), |_| false);
    assert!(
        !seen
            .iter()
            .any(|e| matches!(e, EngineEvent::Failed(_) | EngineEvent::StreamLost)),
        "stop is silent: {seen:?}"
    );
}

/// A short source that never ends during a test.
const CLIP: &str = "av://lavfi:testsrc=size=320x240:rate=25:duration=30";

/// Plays `url` and waits for its first frame.
fn assert_starts(engine: &mut MpvEngine, rx: &Receiver<EngineEvent>, url: &str, what: &str) {
    while rx.try_recv().is_ok() {}
    engine.play(request(url)).unwrap();
    let seen = until(rx, |e| matches!(e, EngineEvent::FirstFrame { .. }));
    assert!(
        matches!(seen.last(), Some(EngineEvent::FirstFrame { .. })),
        "{what}: {seen:?}"
    );
}

/// mpv drops a file replaced before it started, without any event for it.
#[test]
fn a_burst_of_zaps_does_not_silence_the_engine() {
    let mut engine = MpvEngine::headless().expect("libmpv starts");
    let rx = engine.events();
    assert_starts(&mut engine, &rx, CLIP, "before the burst");

    for _ in 0..3 {
        engine.play(request(CLIP)).unwrap();
    }
    let seen = until(&rx, |e| matches!(e, EngineEvent::FirstFrame { .. }));
    assert!(
        matches!(seen.last(), Some(EngineEvent::FirstFrame { .. })),
        "last of the burst: {seen:?}"
    );
    assert_starts(&mut engine, &rx, CLIP, "the channel after the burst");
}

#[test]
fn stopping_at_once_does_not_silence_the_engine() {
    let mut engine = MpvEngine::headless().expect("libmpv starts");
    let rx = engine.events();
    engine.play(request(CLIP)).unwrap();
    engine.stop();
    std::thread::sleep(Duration::from_millis(500));
    assert_starts(&mut engine, &rx, CLIP, "the channel after stop");
}

/// A channel URL may answer with another playlist: mpv then starts one file for the list and
/// one for its entry.
#[test]
fn a_nested_playlist_does_not_silence_the_engine() {
    let dir = std::env::temp_dir().join(format!("tolocha-nested-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tone.wav"), silent_wav(30)).unwrap();
    let list = dir.join("nested.m3u");
    std::fs::write(&list, "#EXTM3U\n#EXTINF:-1,entry\ntone.wav\n").unwrap();

    let mut engine = MpvEngine::headless().expect("libmpv starts");
    let rx = engine.events();
    assert_starts(&mut engine, &rx, list.to_str().unwrap(), "the nested entry");
    assert_starts(&mut engine, &rx, CLIP, "the channel after the list");
    engine.stop();
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 8 kHz mono 8-bit PCM silence.
fn silent_wav(seconds: u32) -> Vec<u8> {
    let data = 8000 * seconds;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + data).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16_u32.to_le_bytes());
    wav.extend([1, 0, 1, 0]);
    wav.extend(8000_u32.to_le_bytes());
    wav.extend(8000_u32.to_le_bytes());
    wav.extend([1, 0, 8, 0]);
    wav.extend(b"data");
    wav.extend(data.to_le_bytes());
    wav.resize(wav.len() + data as usize, 128);
    wav
}
