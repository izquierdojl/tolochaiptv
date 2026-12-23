//! Specification 005: where the guide of a playlist comes from, what is remembered of each
//! attempt and when nothing is connected (data-model.md `playlists.guide_*`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use tolocha_core::guide::{GuideError, GuideOutcome, GuideSummary};
use tolocha_core::library::{GuideChoice, Library, NewPlaylist, PlaylistEdit};
use tolocha_core::model::{GuideMode, PlaylistId, PlaylistSource, RefreshPolicy, Timestamp};
use tolocha_core::ports::{
    CancelToken, FetchError, SecretBackend, SecretId, SecretStore, Store, StoredPlaylist,
};
use tolocha_core::redact::SecretUrl;
use tolocha_core::testing::{
    FakeClock, FakeFetcher, FakeGuideStore, FakeResponse, MemSecretStore, MemStore,
};

const LIST: &str = "http://a.tv/a.m3u";
const DECLARED: &str = "http://g.tv/guide.xml?username=u&password=p";
const OTHER: &str = "http://g.tv/other.xml";

struct Env {
    lib: Library,
    store: Arc<MemStore>,
    secrets: Arc<MemSecretStore>,
    fetcher: Arc<FakeFetcher>,
    guides: FakeGuideStore,
}

fn env() -> Env {
    let store = Arc::new(MemStore::default());
    let secrets = Arc::new(MemSecretStore::new(SecretBackend::System));
    let fetcher = Arc::new(FakeFetcher::new());
    let clock = Arc::new(FakeClock::new(Timestamp(1_000_000)));
    let body = format!("#EXTM3U x-tvg-url=\"{DECLARED}\"\n#EXTINF:-1 tvg-id=\"a\",A\nhttp://x/a\n");
    fetcher.respond(LIST, FakeResponse::body(body));
    fetcher.respond(DECLARED, FakeResponse::body("<tv/>"));
    fetcher.respond(OTHER, FakeResponse::body("<tv/>"));
    Env {
        lib: Library::new(store.clone(), secrets.clone(), fetcher.clone(), clock),
        store,
        secrets,
        fetcher,
        guides: FakeGuideStore::default(),
    }
}

fn add(e: &Env, choice: GuideChoice) -> PlaylistId {
    let mut new = NewPlaylist::new(PlaylistSource::from_url(SecretUrl::new(LIST)));
    new.guide = choice;
    e.lib.add(new, &CancelToken::new(), &mut |_| {}).unwrap().id
}

fn row(e: &Env, id: PlaylistId) -> StoredPlaylist {
    e.store
        .playlists()
        .unwrap()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap()
}

fn load(e: &Env, id: PlaylistId) -> Option<GuideOutcome> {
    e.lib
        .load_guide(id, &e.guides, "es", &CancelToken::new())
        .unwrap()
}

fn edit(e: &Env, id: PlaylistId, guide: GuideChoice) {
    let row = row(e, id);
    let edit = PlaylistEdit {
        name: row.name.as_str().to_owned(),
        source: None,
        user_agent: None,
        referrer: None,
        refresh: RefreshPolicy::Never,
        guide: Some(guide),
    };
    e.lib.edit(id, edit).unwrap();
}

#[test]
fn the_declared_address_is_kept_apart_from_its_credentials() {
    let e = env();
    let id = add(&e, GuideChoice::Declared);
    let guide = row(&e, id).guide;
    assert_eq!(guide.mode, GuideMode::Auto);
    let declared = guide.declared.unwrap();
    assert_eq!(declared.url, None);
    assert!(declared.has_secret);
    assert!(!declared.redacted.as_str().contains("password=p"));
    let secret = e.secrets.get(SecretId::DeclaredGuide(id)).unwrap().unwrap();
    assert_eq!(secret.expose(), DECLARED);
}

#[test]
fn loading_downloads_the_declared_or_the_chosen_address() {
    let e = env();
    let id = add(&e, GuideChoice::Declared);
    e.guides.answer(Ok(GuideSummary {
        channels: 1,
        programmes: 2,
        discarded: 0,
        truncated: false,
    }));
    assert!(matches!(load(&e, id), Some(GuideOutcome::Ok(_))));
    assert_eq!(e.fetcher.requests().last().unwrap().url.expose(), DECLARED);
    let guide = row(&e, id).guide;
    assert_eq!(guide.success_at, Some(Timestamp(1_000_000)));
    assert_eq!(guide.attempts, 0);
    // The channels of the playlist are what the guide is filtered by.
    assert_eq!(
        e.guides.channels(),
        [(Some("a".to_owned()), "A".to_owned())]
    );

    edit(&e, id, GuideChoice::Custom(SecretUrl::new(OTHER)));
    assert_eq!(row(&e, id).guide.mode, GuideMode::Custom);
    load(&e, id);
    assert_eq!(e.fetcher.requests().last().unwrap().url.expose(), OTHER);
}

#[test]
fn off_and_undecided_never_connect_and_turning_off_removes_the_guide() {
    let e = env();
    let id = add(&e, GuideChoice::Off);
    assert_eq!(row(&e, id).guide.mode, GuideMode::Off);
    let calls = e.fetcher.calls();
    assert_eq!(load(&e, id), None);
    e.store.set_guide_mode(id, GuideMode::Ask).unwrap();
    assert_eq!(load(&e, id), None);
    assert_eq!(e.fetcher.calls(), calls);
    // The answer to the one offer.
    e.lib.answer_guide_offer(id, true).unwrap();
    assert_eq!(row(&e, id).guide.mode, GuideMode::Auto);
    e.lib.answer_guide_offer(id, false).unwrap();
    assert_eq!(row(&e, id).guide.mode, GuideMode::Off);
    edit(&e, id, GuideChoice::Off);
    assert!(e.guides.removed().is_empty());
}

#[test]
fn a_failure_only_notes_what_happened() {
    let e = env();
    let id = add(&e, GuideChoice::Declared);
    e.fetcher
        .respond(DECLARED, FakeResponse::Error(FetchError::HttpStatus(404)));
    let outcome = Some(GuideOutcome::Failed(GuideError::HttpStatus(404)));
    assert_eq!(load(&e, id), outcome);
    let guide = row(&e, id).guide;
    assert_eq!(guide.outcome, outcome);
    assert_eq!(guide.attempts, 1);
    assert_eq!(guide.success_at, None);
    assert_eq!(guide.attempted_at, Some(Timestamp(1_000_000)));
    assert!(e.guides.channels().is_empty(), "nothing was replaced");
}

#[test]
fn deleting_a_playlist_forgets_its_three_secrets_and_the_guide() {
    let e = env();
    let id = add(&e, GuideChoice::Custom(SecretUrl::new(DECLARED)));
    assert!(e.secrets.get(SecretId::Guide(id)).unwrap().is_some());
    e.lib.remove(id).unwrap();
    for secret in [
        SecretId::Playlist(id),
        SecretId::Guide(id),
        SecretId::DeclaredGuide(id),
    ] {
        assert!(e.secrets.get(secret).unwrap().is_none(), "{secret:?}");
    }
}
