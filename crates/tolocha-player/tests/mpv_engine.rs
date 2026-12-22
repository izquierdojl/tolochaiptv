//! The libmpv engine against local sources (no network): a synthetic lavfi clip and a closed
//! port. Without a video surface, `FirstFrame` is published on mpv's playback restart.
#![cfg(feature = "mpv")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use tolocha_core::model::StreamProtocol;
use tolocha_core::redact::SecretUrl;
use tolocha_core::timeshift::Window;
use tolocha_core::tracks::{Track, TrackChoice, TrackKind, TrackRef};
use tolocha_player::mpv::MpvEngine;
use tolocha_player::{EngineError, EngineEvent, PlayRequest, PlayerEngine};

fn request(url: &str) -> PlayRequest {
    PlayRequest {
        url: SecretUrl::new(url),
        protocol: StreamProtocol::Http,
        user_agent: Some("TolochaIPTV-test, with comma".into()),
        referrer: None,
        tracks: TrackChoice::default(),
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

/// research.md R-30: the buffer has a fixed ceiling, so it never breaks the memory budget.
#[test]
fn the_buffer_is_limited() {
    let engine = MpvEngine::headless().expect("libmpv starts");
    let option = |name: &str| engine.property(&format!("options/{name}")).unwrap();
    assert_eq!(option("cache-secs").parse::<f64>().unwrap(), 60.0);
    assert_eq!(option("demuxer-max-bytes"), (48 * 1024 * 1024).to_string());
    assert_eq!(option("demuxer-max-back-bytes"), (1024 * 1024).to_string());
    assert_eq!(option("demuxer-donate-buffer"), "yes");
}

fn window(event: &EngineEvent) -> Option<Window> {
    match event {
        EngineEvent::Buffer(window) => Some(*window),
        _ => None,
    }
}

/// A local "channel": 8 kHz mono PCM sent as fast as it is read, endless or `seconds` long.
/// Network streams are cached as the real ones are, which `av://` sources are not.
fn wav_server(seconds: Option<u32>) -> String {
    const RATE: u32 = 8000;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/live.wav", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut client in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut request = [0; 4096];
                let _ = client.read(&mut request);
                let data = seconds.map_or(u32::MAX - 36, |s| s * RATE * 2);
                let length = seconds.map_or_else(String::new, |_| {
                    format!("Content-Length: {}\r\n", data + 44)
                });
                let mut head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\n{length}Connection: close\r\n\r\n"
                )
                .into_bytes();
                head.extend_from_slice(b"RIFF");
                head.extend_from_slice(&(data + 36).to_le_bytes());
                head.extend_from_slice(b"WAVEfmt ");
                // PCM, mono, rate, bytes per second, block, bits.
                head.extend_from_slice(&16u32.to_le_bytes());
                head.extend_from_slice(&1u16.to_le_bytes());
                head.extend_from_slice(&1u16.to_le_bytes());
                head.extend_from_slice(&RATE.to_le_bytes());
                head.extend_from_slice(&(RATE * 2).to_le_bytes());
                head.extend_from_slice(&2u16.to_le_bytes());
                head.extend_from_slice(&16u16.to_le_bytes());
                head.extend_from_slice(b"data");
                head.extend_from_slice(&data.to_le_bytes());
                if client.write_all(&head).is_err() {
                    return;
                }
                let silence = [0; 4096];
                let mut left = u64::from(data);
                while left > 0 {
                    let n = usize::try_from(left.min(4096)).unwrap();
                    if client.write_all(&silence[..n]).is_err() {
                        return;
                    }
                    left -= n as u64;
                }
            });
        }
    });
    url
}

#[test]
fn pausing_fills_the_buffer_and_jumps_stay_inside_it() {
    let mut engine = MpvEngine::headless().expect("libmpv starts");
    let rx = engine.events();
    engine.play(request(&wav_server(None))).unwrap();
    until(&rx, |e| matches!(e, EngineEvent::FirstFrame { .. }));
    engine.set_paused(true);
    let seen = until(&rx, |e| *e == EngineEvent::BufferFull);
    assert_eq!(seen.last(), Some(&EngineEvent::BufferFull), "{seen:?}");

    let seen = until(&rx, |e| matches!(e, EngineEvent::Buffer(_)));
    let before = seen
        .last()
        .and_then(window)
        .expect("periodic buffer events");
    assert!(before.end_ms - before.position_ms > 4000, "{before:?}");
    assert!(before.start_ms <= before.position_ms, "{before:?}");

    engine.seek_by(3000);
    let seen = until(&rx, |e| {
        window(e).is_some_and(|w| w.position_ms >= before.position_ms + 2500)
    });
    assert!(seen.last().and_then(window).is_some(), "{seen:?}");
    let after = within(&rx, Duration::from_secs(2), |_| false);
    assert!(!after.contains(&EngineEvent::BufferFull), "once per pause");
}

#[test]
fn a_stream_that_has_ended_does_not_report_a_full_buffer() {
    let mut engine = MpvEngine::headless().expect("libmpv starts");
    let rx = engine.events();
    engine.play(request(&wav_server(Some(20)))).unwrap();
    until(&rx, |e| matches!(e, EngineEvent::FirstFrame { .. }));
    engine.set_paused(true);
    let seen = within(&rx, Duration::from_secs(3), |_| false);
    assert!(!seen.contains(&EngineEvent::BufferFull), "{seen:?}");
}

/// An EBML element with an eight-byte size.
fn element(id: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    let size = data.len() as u64 | (1 << 56);
    out.extend_from_slice(&size.to_be_bytes());
    out.extend_from_slice(data);
    out
}

fn number(id: &[u8], value: u64) -> Vec<u8> {
    element(id, &value.to_be_bytes())
}

/// A live Matroska "channel" with Spanish and English audio and a Spanish text subtitle.
fn mkv_server() -> String {
    let audio = |n: u64, language: &str| {
        let settings = [
            element(&[0xB5], &8000f64.to_be_bytes()),
            number(&[0x9F], 1),
            number(&[0x62, 0x64], 16),
        ]
        .concat();
        let entry = [
            number(&[0xD7], n),
            number(&[0x73, 0xC5], n),
            number(&[0x83], 2),
            element(&[0x86], b"A_PCM/INT/LIT"),
            element(&[0x22, 0xB5, 0x9C], language.as_bytes()),
            element(&[0xE1], &settings),
        ]
        .concat();
        element(&[0xAE], &entry)
    };
    let subtitle = [
        number(&[0xD7], 3),
        number(&[0x73, 0xC5], 3),
        number(&[0x83], 0x11),
        element(&[0x86], b"S_TEXT/UTF8"),
        element(&[0x22, 0xB5, 0x9C], b"spa"),
    ]
    .concat();
    let header = [
        number(&[0x42, 0x86], 1),
        number(&[0x42, 0xF7], 1),
        number(&[0x42, 0xF2], 4),
        number(&[0x42, 0xF3], 8),
        element(&[0x42, 0x82], b"matroska"),
        number(&[0x42, 0x87], 4),
        number(&[0x42, 0x85], 2),
    ]
    .concat();
    let tracks = [
        audio(1, "spa"),
        audio(2, "eng"),
        element(&[0xAE], &subtitle),
    ]
    .concat();
    let mut start = element(&[0x1A, 0x45, 0xDF, 0xA3], &header);
    // A segment of unknown length.
    start.extend_from_slice(&[0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF]);
    start.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
    start.extend(element(
        &[0x15, 0x49, 0xA9, 0x66],
        &number(&[0x2A, 0xD7, 0xB1], 1_000_000),
    ));
    start.extend(element(&[0x16, 0x54, 0xAE, 0x6B], &tracks));

    let cluster = |second: u64| {
        let mut body = number(&[0xE7], second * 1000);
        let text = [&[0x83, 0, 0, 0][..], b"hola"].concat();
        let group = [element(&[0xA1], &text), number(&[0x9B], 900)].concat();
        body.extend(element(&[0xA0], &group));
        for tenth in 0..10i16 {
            for track in [0x81u8, 0x82] {
                let mut block = vec![track];
                block.extend_from_slice(&(tenth * 100).to_be_bytes());
                block.push(0x80);
                block.extend_from_slice(&[0; 1600]);
                body.extend(element(&[0xA3], &block));
            }
        }
        element(&[0x1F, 0x43, 0xB6, 0x75], &body)
    };

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/live.mkv", listener.local_addr().unwrap());
    let clusters: Vec<Vec<u8>> = (0..600).map(cluster).collect();
    let stream = std::sync::Arc::new((start, clusters));
    std::thread::spawn(move || {
        for mut client in listener.incoming().flatten() {
            let stream = std::sync::Arc::clone(&stream);
            std::thread::spawn(move || {
                let mut request = [0; 4096];
                let _ = client.read(&mut request);
                let head = b"HTTP/1.1 200 OK\r\nContent-Type: video/x-matroska\r\n\
                             Connection: close\r\n\r\n";
                if client.write_all(head).is_err() || client.write_all(&stream.0).is_err() {
                    return;
                }
                for cluster in &stream.1 {
                    if client.write_all(cluster).is_err() {
                        return;
                    }
                }
            });
        }
    });
    url
}

/// The next list of tracks that satisfies `done`.
fn tracks_where(rx: &Receiver<EngineEvent>, done: impl Fn(&[Track]) -> bool) -> Vec<Track> {
    let seen = until(rx, |e| matches!(e, EngineEvent::Tracks(list) if done(list)));
    match seen.last() {
        Some(EngineEvent::Tracks(list)) if done(list) => list.clone(),
        _ => panic!("no such track list: {seen:?}"),
    }
}

fn selected(list: &[Track], kind: TrackKind) -> Option<i64> {
    list.iter()
        .find(|t| t.kind == kind && t.selected)
        .map(|t| t.id)
}

fn latest_window(rx: &Receiver<EngineEvent>) -> Window {
    let seen = within(rx, Duration::from_millis(1200), |_| false);
    assert!(!seen.contains(&EngineEvent::Opening), "not reopened");
    seen.iter().rev().find_map(window).expect("buffer events")
}

#[test]
fn tracks_are_listed_chosen_and_do_not_leak_to_the_next_channel() {
    let mut engine = MpvEngine::headless().expect("libmpv starts");
    let rx = engine.events();
    let url = mkv_server();
    engine.play(request(&url)).unwrap();
    let list = tracks_where(&rx, |l| !l.is_empty());
    let shown: Vec<_> = list
        .iter()
        .map(|t| (t.kind, t.id, t.ordinal, t.language.as_deref()))
        .collect();
    assert_eq!(
        shown,
        [
            (TrackKind::Audio, 1, 1, Some("spa")),
            (TrackKind::Audio, 2, 2, Some("eng")),
            (TrackKind::Subtitle, 1, 1, Some("spa")),
        ]
    );
    assert_eq!(selected(&list, TrackKind::Audio), Some(1));
    assert_eq!(selected(&list, TrackKind::Subtitle), None, "off by default");

    let before = latest_window(&rx);
    engine.select_subtitles(Some(1));
    tracks_where(&rx, |l| selected(l, TrackKind::Subtitle) == Some(1));
    let after = latest_window(&rx);
    assert!(after.start_ms <= before.position_ms + 1000, "buffer kept");
    engine.select_subtitles(None);
    tracks_where(&rx, |l| selected(l, TrackKind::Subtitle).is_none());

    let before = latest_window(&rx);
    engine.select_audio(Some(2));
    tracks_where(&rx, |l| selected(l, TrackKind::Audio) == Some(2));
    let after = latest_window(&rx);
    assert!(
        after.start_ms > before.position_ms + 5000,
        "buffer dropped: {before:?} {after:?}"
    );
    engine.select_subtitles(Some(1));

    let mut english = request(&url);
    english.tracks.audio = Some(TrackRef {
        language: Some("eng".into()),
        title: None,
        ordinal: 2,
    });
    engine.play(english).unwrap();
    until(&rx, |e| *e == EngineEvent::Opening);
    let list = tracks_where(&rx, |l| !l.is_empty());
    assert_eq!(selected(&list, TrackKind::Audio), Some(2), "as remembered");
    assert_eq!(selected(&list, TrackKind::Subtitle), None, "no leak");

    engine.play(request(&url)).unwrap();
    until(&rx, |e| *e == EngineEvent::Opening);
    let list = tracks_where(&rx, |l| !l.is_empty());
    assert_eq!(selected(&list, TrackKind::Audio), Some(1), "no leak");
}

#[test]
fn statistics_are_published_only_while_asked_for() {
    let mut engine = MpvEngine::headless().expect("libmpv starts");
    let rx = engine.events();
    engine.play(request(&wav_server(None))).unwrap();
    until(&rx, |e| matches!(e, EngineEvent::FirstFrame { .. }));
    let quiet = within(&rx, Duration::from_millis(1200), |_| false);
    assert!(!quiet.iter().any(|e| matches!(e, EngineEvent::Stats(_))));

    engine.set_stats(true);
    let seen = within(&rx, Duration::from_millis(2300), |_| false);
    let stats: Vec<_> = seen
        .iter()
        .filter_map(|e| match e {
            EngineEvent::Stats(stats) => Some(stats),
            _ => None,
        })
        .collect();
    assert!((2..=6).contains(&stats.len()), "every 500 ms: {stats:?}");
    let last = stats[stats.len() - 1];
    assert_eq!(
        (last.width, last.height, last.fps_milli),
        (None, None, None)
    );
    assert_eq!(last.hardware, None);
    assert_eq!(last.audio_channels, Some(1));
    assert!(
        last.audio_codec.is_some() && last.ahead_ms.is_some(),
        "{last:?}"
    );

    engine.set_stats(false);
    let after = within(&rx, Duration::from_millis(1500), |_| false);
    let late = after
        .iter()
        .filter(|e| matches!(e, EngineEvent::Stats(_)))
        .count();
    assert!(late <= 1, "stopped: {after:?}");
}

/// Jumps asked for while the previous one is still running add up instead of getting lost.
#[test]
fn jumps_in_a_burst_all_count() {
    let mut engine = MpvEngine::headless().expect("libmpv starts");
    let rx = engine.events();
    engine.play(request(&wav_server(None))).unwrap();
    until(&rx, |e| matches!(e, EngineEvent::FirstFrame { .. }));
    engine.set_paused(true);
    until(&rx, |e| *e == EngineEvent::BufferFull);
    let before = latest_window(&rx).position_ms;
    for _ in 0..8 {
        engine.seek_by(5000);
    }
    for _ in 0..3 {
        engine.seek_by(-5000);
    }
    let moved = latest_window(&rx).position_ms - before;
    // Each jump lands on an audio packet, which adds up to some tenths; a lost one is 5 s.
    assert!((23_500..=26_500).contains(&moved), "moved {moved} ms");
}

#[test]
fn a_jump_out_of_the_buffer_is_reported() {
    let mut engine = MpvEngine::headless().expect("libmpv starts");
    let rx = engine.events();
    engine.play(request(&wav_server(None))).unwrap();
    until(&rx, |e| matches!(e, EngineEvent::Buffer(_)));
    engine.seek_by(500_000);
    let seen = until(&rx, |e| matches!(e, EngineEvent::JumpIgnored(_)));
    assert_eq!(seen.last(), Some(&EngineEvent::JumpIgnored(500_000)));
}
