//! No credential reaches the logs, the interface texts or the data directory outside the
//! secret store (SC-011, FR-045, FR-046).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use common::{PLAYLIST, Run, temp_dir};
use tolocha_core::library::{GuideChoice, NewPlaylist, PlaylistEdit};
use tolocha_core::model::{PlaylistId, PlaylistSource};
use tolocha_core::playback::{Headers, Session};
use tolocha_core::ports::{CancelToken, FetchError, Store};
use tolocha_core::progress::{Progress, ProgressState};
use tolocha_core::redact::SecretUrl;
use tolocha_core::testing::FakeResponse;
use tolocha_core::tracks::TrackChoice;
use tolocha_store::guide::SqliteGuides;
use tolocha_ui::controllers::playlist_form::PlaylistForm;

const USER: &str = "us3rname";
const PASS: &str = "p4ssw0rd";
const TOKEN: &str = "t0k3nvalue";

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }
    fn log(&self, record: &log::Record<'_>) {
        LOG.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(record.args().to_string());
    }
    fn flush(&self) {}
}

fn url(path: &str) -> String {
    format!("http://{USER}:{PASS}@tv.example/{path}?username={USER}&password={PASS}&token={TOKEN}")
}

#[track_caller]
fn assert_clean(what: &str, text: &str) {
    for secret in [USER, PASS, TOKEN] {
        assert!(!text.contains(secret), "{what} shows a credential: {text}");
    }
}

/// Every file of the data directory except the secret store itself.
fn assert_files_clean(dir: &Path) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            assert_files_clean(&path);
        } else if !name.starts_with("secrets") {
            let bytes = std::fs::read(&path).unwrap();
            assert_clean(&name, &String::from_utf8_lossy(&bytes));
        }
    }
}

/// libmpv gets the full URL; whatever it makes the app log must not carry it.
#[cfg(not(target_os = "windows"))]
fn play_an_unreachable_stream() {
    use std::time::Duration;
    use tolocha_player::mpv::MpvEngine;
    use tolocha_player::{EngineEvent, PlayRequest, PlayerEngine};

    let mut engine = MpvEngine::headless().unwrap();
    let events = engine.events();
    engine
        .play(PlayRequest {
            url: SecretUrl::new(format!("http://{USER}:{PASS}@127.0.0.1:9/{TOKEN}.ts")),
            protocol: tolocha_core::model::StreamProtocol::Http,
            user_agent: None,
            referrer: None,
            tracks: tolocha_core::tracks::TrackChoice::default(),
            start_ms: None,
            video: false,
        })
        .unwrap();
    loop {
        let event = events.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_clean("player event", &format!("{event:?}"));
        if matches!(event, EngineEvent::Failed(_)) {
            break;
        }
    }
}

/// A reachable local stream behind a URL with credentials: what the engine says about its
/// tracks and statistics, and what is stored about them, must not carry them either.
#[cfg(not(target_os = "windows"))]
fn play_with_tracks_and_statistics(run: &Run, playlist: PlaylistId) {
    use std::io::{Read, Write};
    use std::time::Duration;
    use tolocha_core::tracks::TrackChoice;
    use tolocha_player::mpv::MpvEngine;
    use tolocha_player::{EngineEvent, PlayRequest, PlayerEngine};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut client in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut request = [0; 4096];
                let _ = client.read(&mut request);
                // 8 kHz mono PCM of unknown length.
                let mut head = b"HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\n\r\nRIFF".to_vec();
                head.extend_from_slice(&u32::MAX.to_le_bytes());
                head.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0");
                head.extend_from_slice(b"\x80\x3e\0\0\x02\0\x10\0data");
                head.extend_from_slice(&(u32::MAX - 36).to_le_bytes());
                let mut sent = client.write_all(&head);
                while sent.is_ok() {
                    sent = client.write_all(&[0; 4096]);
                }
            });
        }
    });
    let mut engine = MpvEngine::headless().unwrap();
    let events = engine.events();
    engine.set_stats(true);
    engine
        .play(PlayRequest {
            url: SecretUrl::new(format!("http://{USER}:{PASS}@{address}/{TOKEN}.wav")),
            protocol: tolocha_core::model::StreamProtocol::Http,
            user_agent: None,
            referrer: None,
            tracks: TrackChoice::default(),
            start_ms: None,
            video: false,
        })
        .unwrap();
    let (mut tracks, mut stats) = (None, false);
    while tracks.is_none() || !stats {
        let event = events.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_clean("player event", &format!("{event:?}"));
        match event {
            EngineEvent::Tracks(list) => tracks = list.into_iter().next(),
            EngineEvent::Stats(_) => stats = true,
            _ => {}
        }
    }
    let choice = TrackChoice {
        audio: tracks.map(|t| t.reference()),
        subtitles: None,
    };
    let key = "name:uno".parse().unwrap();
    run.store.set_track_choice(playlist, &key, &choice).unwrap();
}

/// Specification 004, FR-026: what is kept of a video names no address, and neither does what
/// is logged while it goes on from there.
fn save_and_resume_videos(run: &Run, playlist: PlaylistId) {
    let snapshot = run.library.cached_snapshot(playlist).unwrap().unwrap();
    for channel in &snapshot.channels {
        let progress = Progress {
            key: channel.key.clone(),
            position_ms: 60_000,
            duration_ms: Some(600_000),
            state: ProgressState::Partial,
        };
        assert_clean("progress", &format!("{progress:?}"));
        run.store.save_progress(playlist, &progress).unwrap();
    }
    assert!(run.store.flush(std::time::Duration::from_secs(2)));
    let saved = run.store.progress(playlist).unwrap();
    assert!(!saved.is_empty());
    assert_clean("stored progress", &format!("{saved:?}"));

    let mut session = Session::new(run.clock.clone(), "test");
    let channel = &snapshot.channels[0];
    let commands = session.play_entry(
        channel,
        &Headers::default(),
        TrackChoice::default(),
        saved.into_iter().find(|p| p.key == channel.key),
    );
    log::debug!("{commands:?}");
    session.save_now();
    log::debug!("{:?}", session.take_progress());
}

#[test]
fn credentials_appear_nowhere() {
    log::set_logger(&Capture).unwrap();
    log::set_max_level(log::LevelFilter::Trace);

    let dir = temp_dir();
    let run = Run::open(&dir, 1_000);
    let list = url("list.m3u");
    run.fetcher.respond(&list, FakeResponse::body(PLAYLIST));
    let source = PlaylistSource::from_url(SecretUrl::new(list.as_str()));
    let added = run
        .library
        .add(NewPlaylist::new(source), &CancelToken::new(), &mut |_| {})
        .unwrap();

    // The playlist row, what the manager and the form build from it.
    let rows = run.store.playlists().unwrap();
    assert_clean("playlist row", &format!("{rows:?}"));
    let form = PlaylistForm::edit(&rows[0], Vec::new());
    assert_clean("edit form", form.url());

    // Failures: a refresh and a second add.
    run.fetcher
        .respond(&list, FakeResponse::Error(FetchError::HttpStatus(403)));
    let failed = run
        .library
        .load(added.id, &CancelToken::new(), &mut |_| {})
        .unwrap_err();
    assert_clean("load error", &format!("{failed} {failed:?}"));
    let other = url("missing.m3u");
    run.fetcher
        .respond(&other, FakeResponse::Error(FetchError::Unreachable));
    let source = PlaylistSource::from_url(SecretUrl::new(other.as_str()));
    let err = run
        .library
        .add(NewPlaylist::new(source), &CancelToken::new(), &mut |_| {})
        .unwrap_err();
    assert_clean("add error", &format!("{err} {err:?}"));
    for request in run.fetcher.requests() {
        assert_clean("request", &format!("{request:?}"));
    }

    #[cfg(not(target_os = "windows"))]
    {
        play_an_unreachable_stream();
        play_with_tracks_and_statistics(&run, added.id);
    }

    save_and_resume_videos(&run, added.id);

    load_guides_with_credentials(&run, added.id);

    export_and_import(&run, &dir);

    let log = LOG.lock().unwrap_or_else(PoisonError::into_inner);
    for line in log.iter() {
        assert_clean("log", line);
    }
    assert_files_clean(&dir);
}

/// Specification 005, FR-046: nothing about a copy names an address or the password, in the
/// file, in what is shown, in the errors or in what is left on either device.
fn export_and_import(run: &Run, dir: &Path) {
    use tolocha_store::backup::{Backups, ImportMode};
    use tolocha_store::changes::SqliteChanges;

    let backups = |run: &Run, dir: &Path| {
        let secrets = tolocha_store::secrets::open_secret_store(dir, None);
        let store = run.store.as_ref().clone();
        Backups::new(store.clone(), SqliteChanges::new(store, secrets))
    };
    let mut file = Vec::new();
    let report = backups(run, dir)
        .export(TOKEN, "PC", "0.0.0", &mut file)
        .unwrap();
    assert_clean("export report", &format!("{report:?}"));
    assert_clean("copy", &String::from_utf8_lossy(&file));

    let other = temp_dir();
    let target = Run::open(&other, 2_000);
    let importer = backups(&target, &other);
    let wrong = importer
        .open(&mut file.as_slice(), "not the password")
        .map(|_| ())
        .unwrap_err();
    assert_clean("import error", &format!("{wrong} {wrong:?}"));
    let opened = importer.open(&mut file.as_slice(), TOKEN).unwrap();
    assert_clean("summary", &format!("{:?}", opened.summary()));
    let changed = importer.apply(opened, ImportMode::Combine).unwrap();
    assert_clean("changes", &format!("{changed:?}"));
    let rows = target.store.playlists().unwrap();
    assert!(!rows.is_empty());
    assert_clean("imported rows", &format!("{rows:?}"));
    assert_files_clean(&other);
}

/// Specification 005, FR-007: the address of a guide is as private as that of the list, when
/// it loads and when it fails.
fn load_guides_with_credentials(run: &Run, playlist: PlaylistId) {
    let guides = SqliteGuides::new(run.store.dir());
    let guide = url("guide.xml");
    let missing = url("gone.xml");
    run.fetcher.respond(
        &guide,
        FakeResponse::body(
            "<tv><programme start=\"19700101000000\" stop=\"19700101010000\" channel=\"one\">\
             <title>x</title></programme></tv>",
        ),
    );
    run.fetcher
        .respond(&missing, FakeResponse::Error(FetchError::HttpStatus(401)));
    for address in [&guide, &missing] {
        let row = run.store.playlists().unwrap().remove(0);
        let edit = PlaylistEdit {
            name: row.name.as_str().to_owned(),
            source: None,
            user_agent: None,
            referrer: None,
            refresh: row.refresh,
            guide: Some(GuideChoice::Custom(SecretUrl::new(address.as_str()))),
        };
        run.library.edit(playlist, edit).unwrap();
        let outcome = run
            .library
            .load_guide(playlist, &guides, "es", &CancelToken::new())
            .unwrap();
        assert!(outcome.is_some());
        let rows = run.store.playlists().unwrap();
        assert_clean("guide row", &format!("{rows:?} {outcome:?}"));
        let form = PlaylistForm::edit(&rows[0], Vec::new());
        assert_clean("guide field", form.guide_url());
    }
    for request in run.fetcher.requests() {
        assert_clean("request", &format!("{request:?}"));
    }
}

/// Specification 005, FR-038: the check for a new version says nothing about the user.
#[test]
fn the_version_check_carries_no_identification() {
    use tolocha_core::release::{Version, check, releases_url};
    use tolocha_core::testing::FakeFetcher;

    let fetcher = FakeFetcher::new();
    check(&fetcher, Version::current());
    let request = &fetcher.requests()[0];
    assert_eq!(request.url.expose(), releases_url());
    assert!(!request.url.expose().contains('?'));
    assert_eq!((&request.user_agent, &request.referrer), (&None, &None));
}
