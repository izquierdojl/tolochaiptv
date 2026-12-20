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
