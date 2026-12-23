//! Specification 005, block B, over the real stores: two devices with their databases and
//! secrets join on 127.0.0.1 (FR-023, FR-024, FR-030, FR-031; US4 and US5). Nothing logged
//! names an address, a channel or a code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use common::{Run, temp_dir};
use tolocha_core::identity::ChannelKey;
use tolocha_core::model::{GuideMode, PlaylistId, PlaylistName, RefreshPolicy, Timestamp};
use tolocha_core::ports::{PlaylistDraft, Store, StoredSource};
use tolocha_core::progress::{Progress, ProgressState};
use tolocha_core::redact::SecretUrl;
use tolocha_core::tracks::{TrackChoice, TrackRef};
use tolocha_store::changes::SqliteChanges;
use tolocha_sync::{Config, Event, Sharing};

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

struct Device {
    run: Run,
    changes: SqliteChanges,
    sharing: Sharing,
    events: Receiver<Event>,
}

fn device(name: &str) -> Device {
    let dir = temp_dir();
    let run = Run::open(&dir, 1_000);
    let secrets = tolocha_store::secrets::open_secret_store(&dir, None);
    let changes = SqliteChanges::new(run.store.as_ref().clone(), Arc::clone(&secrets));
    let mut config = Config::new(name, "linux", "0.5.0");
    config.port = 0;
    config.multicast = false;
    config.retries = vec![Duration::from_millis(100); 3];
    let (send, events) = mpsc::channel();
    let send = Mutex::new(send);
    let sharing = Sharing::new(
        Arc::new(changes.clone()),
        secrets,
        config,
        Arc::new(move |event| {
            let _ = send.lock().unwrap().send(event);
        }),
    );
    Device {
        run,
        changes,
        sharing,
        events,
    }
}

impl Device {
    fn id(&self, name: &str) -> Option<PlaylistId> {
        self.run
            .store
            .playlists()
            .unwrap()
            .into_iter()
            .find(|p| p.name.as_str() == name)
            .map(|p| p.id)
    }

    fn wait(&self, wanted: impl Fn(&Event) -> bool) {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let event = self
                .events
                .recv_timeout(left)
                .expect("the event did not come");
            if wanted(&event) {
                return;
            }
        }
    }

    fn add(&self, name: &str, source: StoredSource) -> PlaylistId {
        self.run
            .store
            .upsert_playlist(&PlaylistDraft {
                id: None,
                name: PlaylistName::new(name).unwrap(),
                source,
                user_agent: None,
                referrer: None,
                refresh: RefreshPolicy::Never,
                last_used_at: Timestamp(1),
                guide_mode: GuideMode::Off,
                guide_custom: None,
            })
            .unwrap()
    }
}

#[track_caller]
fn eventually(what: &str, done: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < until, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

const SECRET: &str = "http://us3r:p4ss@tv.example/list.m3u";
const CHANNEL: &str = "Canal Reservado";

#[test]
fn two_devices_share_everything_over_their_stores() {
    log::set_logger(&Capture).unwrap();
    log::set_max_level(log::LevelFilter::Trace);
    let (a, b) = (device("sala"), device("caja"));

    // Nothing listens until the user asks.
    a.sharing.start();
    assert_eq!(a.sharing.address(), None);

    // One list with credentials, and one made from a file.
    let url = SecretUrl::new(SECRET.to_owned());
    let casa = a.add(
        "Casa",
        StoredSource::Url {
            redacted: url.redacted(),
            url: None,
            has_secret: true,
        },
    );
    let secrets = tolocha_store::secrets::open_secret_store(a.run.store.dir(), None);
    secrets
        .put(tolocha_core::ports::SecretId::Playlist(casa), &url)
        .unwrap();
    let file = temp_dir().join("pueblo.m3u");
    let content = format!("#EXTM3U\n#EXTINF:-1,{CHANNEL}\nhttp://tv.example/uno.ts\n");
    std::fs::write(&file, &content).unwrap();
    let pueblo = a.add("Pueblo", StoredSource::File { path: file });
    a.run
        .library
        .load(pueblo, &Default::default(), &mut |_| {})
        .unwrap();
    let key: ChannelKey = "name:canal reservado".parse().unwrap();

    let code = a.sharing.show_code().unwrap();
    let port = a.sharing.address().unwrap().port();
    b.sharing
        .join(SocketAddr::from((Ipv4Addr::LOCALHOST, port)), &code);
    b.wait(|e| {
        assert!(!matches!(e, Event::JoinFailed(_)), "{e:?}");
        matches!(e, Event::Joined)
    });

    eventually("both lists are there", || {
        b.id("Casa").is_some() && b.id("Pueblo").is_some()
    });
    let casa_b = b.id("Casa").unwrap();
    let pueblo_b = b.id("Pueblo").unwrap();
    let there = tolocha_store::secrets::open_secret_store(b.run.store.dir(), None);
    assert_eq!(
        there
            .get(tolocha_core::ports::SecretId::Playlist(casa_b))
            .unwrap()
            .map(|u| u.expose().to_owned()),
        Some(SECRET.to_owned())
    );
    eventually("the file of the list arrives", || {
        b.run
            .library
            .load(pueblo_b, &Default::default(), &mut |_| {})
            .is_ok()
    });
    assert_eq!(b.changes.copies().unwrap().get(&pueblo_b).unwrap(), "sala");
    assert!(a.changes.copies().unwrap().is_empty());

    // What is watched and chosen travels too.
    let progress = Progress {
        key: key.clone(),
        position_ms: 61_000,
        duration_ms: Some(600_000),
        state: ProgressState::Partial,
    };
    b.run.store.save_progress(pueblo_b, &progress).unwrap();
    b.run
        .store
        .record_play(pueblo_b, &key, CHANNEL, Timestamp(5_000))
        .unwrap();
    let choice = TrackChoice {
        audio: Some(TrackRef {
            language: Some("es".into()),
            title: None,
            ordinal: 1,
        }),
        subtitles: None,
    };
    b.run
        .store
        .set_track_choice(pueblo_b, &key, &choice)
        .unwrap();
    b.sharing.sync_now();
    eventually("the first sees it", || {
        a.run.store.progress(pueblo).unwrap() == vec![progress.clone()]
            && a.run.store.history(pueblo).unwrap().len() == 1
            && a.run.store.track_choice(pueblo, &key).unwrap() == choice
    });

    a.run.store.clear_history(pueblo).unwrap();
    a.sharing.sync_now();
    eventually("clearing the history clears it there", || {
        b.run.store.history(pueblo_b).unwrap().is_empty()
            && b.run.store.progress(pueblo_b).unwrap().is_empty()
    });

    b.run.library.delete(casa_b).unwrap();
    b.sharing.sync_now();
    eventually("a deleted list goes everywhere", || a.id("Casa").is_none());

    a.sharing.stop();
    b.sharing.stop();
    let log = LOG.lock().unwrap_or_else(PoisonError::into_inner);
    for line in log.iter() {
        for private in ["us3r", "p4ss", "tv.example", CHANNEL, code.as_str()] {
            assert!(
                !line.contains(private),
                "the log names something private: {line}"
            );
        }
    }
}
