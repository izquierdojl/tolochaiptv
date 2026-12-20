//! Development helper: adds a local playlist file to a data directory, as the app would.
//!
//! `cargo run -p tolocha-app --example seed -- <root> <playlist.m3u>` uses `<root>/data`, the
//! layout of `tolochaiptv --data-dir <root>`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tolocha_core::library::{Library, NewPlaylist};
use tolocha_core::model::{PlaylistSource, Timestamp};
use tolocha_core::ports::{CancelToken, Clock, Store};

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
    println!("added playlist {} with {:?}", added.id.0, added.outcome);
}
