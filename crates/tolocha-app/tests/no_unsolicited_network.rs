//! The network is only used after a user action or a configured refresh (FR-044).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{PLAYLIST, Run, temp_dir};
use tolocha_core::library::NewPlaylist;
use tolocha_core::model::{PlaylistSource, RefreshPolicy};
use tolocha_core::ports::{CancelToken, Store};
use tolocha_core::redact::SecretUrl;
use tolocha_core::refresh::RefreshScheduler;
use tolocha_core::search::SearchIndex;
use tolocha_core::testing::FakeResponse;

const URL: &str = "http://tv.example/list.m3u";

/// What the app does when it starts: read the playlists, show the cached one, index it and
/// ask the scheduler what is due. Returns how many downloads that needed.
fn start(dir: &std::path::Path, now: i64) -> usize {
    let run = Run::open(dir, now);
    run.fetcher.respond(URL, FakeResponse::body(PLAYLIST));
    let playlists = run.store.playlists().unwrap();
    for playlist in &playlists {
        let snapshot = run.library.cached_snapshot(playlist.id).unwrap().unwrap();
        SearchIndex::build(snapshot);
        run.store.favorites(playlist.id).unwrap();
        run.store.history(playlist.id).unwrap();
    }
    let mut scheduler = RefreshScheduler::new(run.clock.clone());
    for id in scheduler.due(&playlists) {
        run.library
            .load(id, &CancelToken::new(), &mut |_| {})
            .unwrap();
    }
    // A later check in the same session.
    for id in scheduler.due(&run.store.playlists().unwrap()) {
        run.library
            .load(id, &CancelToken::new(), &mut |_| {})
            .unwrap();
    }
    run.fetcher.calls()
}

fn add(dir: &std::path::Path, refresh: RefreshPolicy) {
    let run = Run::open(dir, 1_000);
    run.fetcher.respond(URL, FakeResponse::body(PLAYLIST));
    let source = PlaylistSource::from_url(SecretUrl::new(URL));
    let mut new = NewPlaylist::new(source);
    new.refresh = Some(refresh);
    run.library
        .add(new, &CancelToken::new(), &mut |_| {})
        .unwrap();
    assert_eq!(run.fetcher.calls(), 1, "adding is the user's action");
}

#[test]
fn an_empty_app_stays_offline() {
    assert_eq!(start(&temp_dir(), 1_000), 0);
}

#[test]
fn a_playlist_that_never_refreshes_is_not_downloaded_again() {
    let dir = temp_dir();
    add(&dir, RefreshPolicy::Never);
    assert_eq!(start(&dir, 90 * 24 * 3_600_000), 0);
}

#[test]
fn a_fresh_daily_playlist_waits_until_it_is_a_day_old() {
    let dir = temp_dir();
    add(&dir, RefreshPolicy::Daily);
    assert_eq!(start(&dir, 2_000), 0);
    assert_eq!(start(&dir, 25 * 3_600_000), 1);
}

#[test]
fn refresh_on_startup_downloads_once_per_session() {
    let dir = temp_dir();
    add(&dir, RefreshPolicy::OnStartup);
    assert_eq!(start(&dir, 2_000), 1);
}
