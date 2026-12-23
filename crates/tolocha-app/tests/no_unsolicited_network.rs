//! The network is only used after a user action or a configured refresh (FR-044).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{PLAYLIST, Run, temp_dir};
use tolocha_core::library::NewPlaylist;
use tolocha_core::model::{PlaylistSource, RefreshPolicy};
use tolocha_core::ports::{CancelToken, Store};
use tolocha_core::progress::{Progress, ProgressState};
use tolocha_core::redact::SecretUrl;
use tolocha_core::refresh::RefreshScheduler;
use tolocha_core::search::SearchIndex;
use tolocha_core::testing::FakeResponse;
use tolocha_core::video::looks_like_video;
use tolocha_ui::controllers::player::{COUNTDOWN_SECONDS, Player, PlayerEffect};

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

/// Specification 004, FR-002 and FR-031: what the lists, the context menu, marking and the
/// countdown need is known without connecting to any video.
#[test]
fn videos_are_listed_marked_and_counted_down_offline() {
    let dir = temp_dir();
    add(&dir, RefreshPolicy::Never);
    let run = Run::open(&dir, 2_000);
    let playlist = run.store.playlists().unwrap()[0].id;
    let snapshot = run.library.cached_snapshot(playlist).unwrap().unwrap();
    for channel in &snapshot.channels {
        // Whether it is offered the marks and counted down to.
        let _ = looks_like_video(&channel.url);
    }
    let key = snapshot.channels[0].key.clone();
    let watched = Progress {
        key: key.clone(),
        position_ms: 0,
        duration_ms: None,
        state: ProgressState::Watched,
    };
    run.store.save_progress(playlist, &watched).unwrap();
    run.store.progress(playlist).unwrap();
    run.store.delete_progress(playlist, &key).unwrap();

    // Nothing is asked to be played until the last second.
    let mut player = Player::new(vec![0, 1], 0);
    player.ended(player.following());
    for _ in 1..COUNTDOWN_SECONDS {
        assert_eq!(player.tick_countdown(), PlayerEffect::Changed);
    }
    assert_eq!(player.tick_countdown(), PlayerEffect::Play(1));
    assert_eq!(run.fetcher.calls(), 0);
}

/// Specification 005, FR-038: new versions are only asked for when the user asked for it.
#[test]
fn versions_are_not_checked_unless_turned_on_and_then_once_a_day() {
    use tolocha_core::release::{Version, check, check_due, releases_url};
    use tolocha_core::testing::FakeFetcher;

    let dir = temp_dir();
    add(&dir, RefreshPolicy::Never);
    let fetcher = FakeFetcher::new();
    fetcher.respond(releases_url(), FakeResponse::body("{}"));
    // Start-up, as the app does it: ask only when due.
    let launch = |now: i64| {
        let run = Run::open(&dir, now);
        let mut settings = run.store.settings().unwrap();
        let now = tolocha_core::model::Timestamp::from_millis(now);
        if check_due(settings.update_check, settings.update_checked_at, now) {
            check(&fetcher, Version::current());
            settings.update_checked_at = Some(now);
            run.store.save_settings(&settings).unwrap();
        }
    };
    launch(2_000);
    assert_eq!(fetcher.calls(), 0, "off by default");

    let run = Run::open(&dir, 2_000);
    let mut settings = run.store.settings().unwrap();
    settings.update_check = true;
    run.store.save_settings(&settings).unwrap();
    for hour in [1, 2, 20, 24] {
        launch(hour * 3_600_000);
    }
    assert_eq!(fetcher.calls(), 1);
    launch(26 * 3_600_000);
    assert_eq!(fetcher.calls(), 2);
}

/// Specification 005, FR-001 and FR-003: no guide is downloaded before the user chooses it, nor
/// with it turned off; turned on, once a day.
#[test]
fn guides_are_only_downloaded_when_turned_on() {
    use tolocha_core::guide::schedule::guide_due;
    use tolocha_core::library::{GuideChoice, guide_state};
    use tolocha_core::model::GuideMode;
    use tolocha_core::ports::Clock;
    use tolocha_store::guide::SqliteGuides;

    const GUIDE: &str = "http://epg.example/guide.xml";
    let dir = temp_dir();
    let run = Run::open(&dir, 1_000);
    let list = format!("#EXTM3U x-tvg-url=\"{GUIDE}\"\n#EXTINF:-1 tvg-id=\"a\",A\nhttp://x/a\n");
    run.fetcher.respond(URL, FakeResponse::body(list));
    run.fetcher.respond(GUIDE, FakeResponse::body("<tv/>"));
    let mut new = NewPlaylist::new(PlaylistSource::from_url(SecretUrl::new(URL)));
    new.guide = GuideChoice::Off;
    let id = run
        .library
        .add(new, &CancelToken::new(), &mut |_| {})
        .unwrap()
        .id;
    let guides = SqliteGuides::new(&dir);
    let check = |run: &Run| {
        let row = run.store.playlists().unwrap().remove(0);
        if guide_due(&guide_state(&row.guide), run.clock.now()) {
            run.library
                .load_guide(row.id, &guides, "es", &CancelToken::new())
                .unwrap();
        }
        // Also when asked for directly, as "Update now" does.
        run.library
            .load_guide(row.id, &guides, "es", &CancelToken::new())
            .unwrap()
    };
    for mode in [GuideMode::Off, GuideMode::Ask] {
        run.store.set_guide_mode(id, mode).unwrap();
        assert_eq!(check(&run), None);
        assert_eq!(run.fetcher.calls(), 1, "only the playlist, {mode:?}");
    }
    run.library.answer_guide_offer(id, true).unwrap();
    check(&run);
    assert!(run.fetcher.calls() > 1);
}

/// Specification 005, FR-018 and SC-009: with sharing off, nothing listens or connects.
#[test]
fn nothing_listens_until_sharing_is_turned_on() {
    use std::sync::Arc;
    use tolocha_store::changes::SqliteChanges;
    use tolocha_sync::{Config, Sharing};

    let dir = temp_dir();
    let run = Run::open(&dir, 1_000);
    assert!(!run.store.settings().unwrap().sharing, "off by default");
    let secrets = tolocha_store::secrets::open_secret_store(&dir, None);
    let changes = SqliteChanges::new(run.store.as_ref().clone(), Arc::clone(&secrets));
    let sharing = Sharing::new(
        Arc::new(changes),
        secrets,
        Config::new("x", "linux", "0"),
        Arc::new(|event| panic!("{event:?}")),
    );
    sharing.start();
    sharing.sync_now();
    assert_eq!(sharing.address(), None);
    assert!(!sharing.status().unwrap().in_group);
}
