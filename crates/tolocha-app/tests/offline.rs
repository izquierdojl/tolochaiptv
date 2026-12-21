//! With data from a previous run and no network, everything local keeps working and a failed
//! refresh is silent (FR-043).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{PLAYLIST, Run, temp_dir};
use tolocha_core::library::NewPlaylist;
use tolocha_core::model::{Favorite, PlaylistSource, RefreshPolicy, Timestamp};
use tolocha_core::ports::{CancelToken, FetchError, LogoCache, LogoLookup, Store};
use tolocha_core::redact::SecretUrl;
use tolocha_core::refresh::{RefreshScheduler, announce_failure};
use tolocha_core::search::{Scope, SearchIndex};
use tolocha_core::testing::FakeResponse;
use tolocha_store::logos::DEFAULT_LIMIT_BYTES;

const URL: &str = "http://tv.example/list.m3u";
const LOGO: &str = "http://logos.example/one.png";

#[test]
fn everything_local_works_without_network() {
    let dir = temp_dir();
    let id = {
        let run = Run::open(&dir, 1_000);
        run.fetcher.respond(URL, FakeResponse::body(PLAYLIST));
        let source = PlaylistSource::from_url(SecretUrl::new(URL));
        let mut new = NewPlaylist::new(source);
        new.refresh = Some(RefreshPolicy::OnStartup);
        let added = run
            .library
            .add(new, &CancelToken::new(), &mut |_| {})
            .unwrap();
        let channel = &added.snapshot.channels[0];
        run.store
            .set_favorites(
                added.id,
                &[Favorite {
                    playlist_id: added.id,
                    key: channel.key.clone(),
                    last_known_name: channel.name.clone(),
                    position: 0,
                }],
            )
            .unwrap();
        run.store
            .record_play(
                added.id,
                &channel.key,
                &channel.name,
                Timestamp::from_millis(2_000),
            )
            .unwrap();
        let logos = run
            .store
            .logo_cache(run.clock.clone(), DEFAULT_LIMIT_BYTES)
            .unwrap();
        logos.store(LOGO, b"\x89PNG\r\n\x1a\nlogo").unwrap();
        added.id
    };

    let run = Run::open(&dir, 48 * 3_600_000);
    run.fetcher
        .respond(URL, FakeResponse::Error(FetchError::Unreachable));
    let playlists = run.store.playlists().unwrap();
    let mut scheduler = RefreshScheduler::new(run.clock.clone());
    for due in scheduler.due(&playlists) {
        let err = run
            .library
            .load(due, &CancelToken::new(), &mut |_| {})
            .unwrap_err();
        assert!(!announce_failure(&err), "being offline raises no notice");
    }
    assert_eq!(run.fetcher.calls(), 1);

    let snapshot = run.library.cached_snapshot(id).unwrap().unwrap();
    assert_eq!(snapshot.channels.len(), 2);
    assert_eq!(run.store.favorites(id).unwrap().len(), 1);
    assert_eq!(run.store.history(id).unwrap().len(), 1);
    let index = SearchIndex::build(snapshot);
    let found = index.query("uno", Scope::All, &[], &CancelToken::new());
    assert_eq!(found.map(|r| r.len()), Some(1));
    let logos = run
        .store
        .logo_cache(run.clock.clone(), DEFAULT_LIMIT_BYTES)
        .unwrap();
    assert!(matches!(logos.get(LOGO), LogoLookup::Hit(_)));
}
