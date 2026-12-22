//! Development helper: adds a local playlist file to a data directory, as the app would.
//!
//! `cargo run -p tolocha-app --example seed -- <root> <playlist.m3u> [progress]` uses
//! `<root>/data`, the layout of `tolochaiptv --data-dir <root>`. With `progress`, that many of
//! its first entries are left halfway or watched, to measure the lists with them (SC-007).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tolocha_core::library::{Library, NewPlaylist};
use tolocha_core::model::{PlaylistSource, Timestamp};
use tolocha_core::ports::{CancelToken, Clock, Store};
use tolocha_core::progress::{Progress, ProgressState};

struct Wall;

impl Clock for Wall {
    fn now(&self) -> Timestamp {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis();
        Timestamp::from_millis(i64::try_from(ms).unwrap())
    }
    fn monotonic(&self) -> Instant {
        Instant::now()
    }
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().expect("data root"));
    let file = PathBuf::from(args.next().expect("playlist file"));
    let progress: usize = args.next().map_or(0, |n| {
        n.to_str().expect("a number").parse().expect("a number")
    });
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let store: Arc<dyn Store> =
        Arc::new(tolocha_store::store::SqliteStore::open(&data, Some("es-ES")).unwrap());
    let secrets = tolocha_store::secrets::open_secret_store(&data, None);
    let library = Library::new(
        Arc::clone(&store),
        secrets,
        Arc::new(tolocha_net::UreqFetcher::for_playlists()),
        Arc::new(Wall),
    );
    let path = std::fs::canonicalize(file).unwrap();
    let added = library
        .add(
            NewPlaylist::new(PlaylistSource::File { path }),
            &CancelToken::new(),
            &mut |_| {},
        )
        .unwrap();
    let mut settings = store.settings().unwrap();
    settings.active_playlist = Some(added.id);
    store.save_settings(&settings).unwrap();
    let snapshot = library.cached_snapshot(added.id).unwrap().unwrap();
    for (i, channel) in snapshot.channels.iter().take(progress).enumerate() {
        let watched = i % 3 == 0;
        let row = Progress {
            key: channel.key.clone(),
            position_ms: if watched { 0 } else { 600_000 },
            duration_ms: Some(3_600_000),
            state: if watched {
                ProgressState::Watched
            } else {
                ProgressState::Partial
            },
        };
        store.save_progress(added.id, &row).unwrap();
    }
    assert!(store.flush(std::time::Duration::from_secs(30)));
    println!("added playlist {} with {:?}", added.id.0, added.outcome);
}
