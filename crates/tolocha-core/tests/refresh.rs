//! T100 — `RefreshScheduler` (data-model.md Playlist.refresh, Playlist.last_attempt; FR-007,
//! FR-008).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::time::Duration;

use tolocha_core::library::{Library, NewPlaylist};
use tolocha_core::model::{
    LoadError, LoadOutcome, PlaylistId, PlaylistName, PlaylistSource, RefreshPolicy, Timestamp,
};
use tolocha_core::ports::{
    CancelToken, FetchError, SecretBackend, Store, StoredPlaylist, StoredSource,
};
use tolocha_core::redact::{RedactedUrl, SecretUrl};
use tolocha_core::refresh::{RefreshScheduler, announce_failure};
use tolocha_core::testing::{FakeClock, FakeFetcher, FakeResponse, MemSecretStore, MemStore};

const HOUR: i64 = 3_600_000;

fn playlist(id: i64, refresh: RefreshPolicy) -> StoredPlaylist {
    StoredPlaylist {
        id: PlaylistId(id),
        name: PlaylistName::new(format!("P{id}")).unwrap(),
        source: StoredSource::Url {
            url: Some(SecretUrl::new("http://x/l.m3u")),
            redacted: RedactedUrl::from_raw("http://x/l.m3u"),
            has_secret: false,
        },
        user_agent: None,
        referrer: None,
        refresh,
        last_success_at: None,
        last_attempt: None,
        last_used_at: Timestamp(0),
        content_hash: None,
        guide: Default::default(),
    }
}

#[test]
fn on_startup_runs_once_per_session_and_never_never() {
    let clock = Arc::new(FakeClock::new(Timestamp(100 * HOUR)));
    let mut s = RefreshScheduler::new(clock);
    let lists = [
        playlist(1, RefreshPolicy::OnStartup),
        playlist(2, RefreshPolicy::Never),
    ];
    assert_eq!(s.due(&lists), [PlaylistId(1)]);
    assert!(s.due(&lists).is_empty(), "only once per session");
}

#[test]
fn daily_after_24_hours() {
    let clock = Arc::new(FakeClock::new(Timestamp(100 * HOUR)));
    let mut s = RefreshScheduler::new(clock.clone());
    let mut daily = playlist(1, RefreshPolicy::Daily);
    assert_eq!(
        s.due(std::slice::from_ref(&daily)),
        [PlaylistId(1)],
        "never loaded"
    );
    daily.last_success_at = Some(Timestamp(100 * HOUR));
    assert!(s.due(std::slice::from_ref(&daily)).is_empty());
    clock.advance(Duration::from_secs(23 * 3600));
    assert!(s.due(std::slice::from_ref(&daily)).is_empty());
    clock.advance(Duration::from_secs(3600));
    assert_eq!(s.due(std::slice::from_ref(&daily)), [PlaylistId(1)]);
}

#[test]
fn a_recent_failure_postpones_the_next_try() {
    let clock = Arc::new(FakeClock::new(Timestamp(100 * HOUR)));
    let mut s = RefreshScheduler::new(clock.clone());
    let mut daily = playlist(1, RefreshPolicy::Daily);
    daily.last_success_at = Some(Timestamp(10 * HOUR));
    daily.last_attempt = Some(LoadOutcome::Failed {
        reason: LoadError::Unreachable,
        at: Timestamp(100 * HOUR - HOUR / 2),
    });
    assert!(
        s.due(std::slice::from_ref(&daily)).is_empty(),
        "retry waits"
    );
    clock.advance(Duration::from_secs(1800));
    assert_eq!(s.due(std::slice::from_ref(&daily)), [PlaylistId(1)]);
    assert!(s.next_check() <= Duration::from_secs(3600));
}

#[test]
fn offline_failures_are_silent() {
    assert!(!announce_failure(&LoadError::Unreachable));
    assert!(!announce_failure(&LoadError::Timeout));
    assert!(!announce_failure(&LoadError::Cancelled));
    assert!(announce_failure(&LoadError::HttpStatus(404)));
    assert!(announce_failure(&LoadError::NotM3u {
        looks_like_stream: false
    }));
}

#[test]
fn a_failed_refresh_keeps_the_snapshot_and_records_the_attempt() {
    let store = Arc::new(MemStore::default());
    let fetcher = Arc::new(FakeFetcher::new());
    let clock = Arc::new(FakeClock::new(Timestamp(5 * HOUR)));
    let lib = Library::new(
        store.clone(),
        Arc::new(MemSecretStore::new(SecretBackend::System)),
        fetcher.clone(),
        clock.clone(),
    );
    fetcher.respond(
        "http://x/l.m3u",
        FakeResponse::body("#EXTM3U\n#EXTINF:-1,Uno\nhttp://s/1\n"),
    );
    let id = lib
        .add(
            NewPlaylist::new(PlaylistSource::from_url(SecretUrl::new("http://x/l.m3u"))),
            &CancelToken::new(),
            &mut |_| {},
        )
        .unwrap()
        .id;
    fetcher.respond(
        "http://x/l.m3u",
        FakeResponse::Error(FetchError::Unreachable),
    );
    clock.advance(Duration::from_secs(60));
    assert_eq!(
        lib.load(id, &CancelToken::new(), &mut |_| {}).unwrap_err(),
        LoadError::Unreachable
    );
    assert_eq!(lib.cached_snapshot(id).unwrap().unwrap().channels.len(), 1);
    let row = store.playlists().unwrap().pop().unwrap();
    assert!(matches!(
        row.last_attempt,
        Some(LoadOutcome::Failed {
            reason: LoadError::Unreachable,
            ..
        })
    ));
    assert_eq!(row.last_success_at, Some(Timestamp(5 * HOUR)));
}
