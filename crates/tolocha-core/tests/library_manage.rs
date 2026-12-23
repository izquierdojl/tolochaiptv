//! T099 — managing playlists: rename, edit, delete, activate, per-playlist isolation
//! (FR-006, FR-009, FR-033; data-model.md Playlist.last_used_at).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::time::Duration;

use tolocha_core::library::{Library, ManageError, NewPlaylist, PlaylistEdit};
use tolocha_core::model::{Favorite, PlaylistId, PlaylistSource, RefreshPolicy, Timestamp};
use tolocha_core::ports::{CancelToken, SecretBackend, SecretId, SecretStore, Store, StoredSource};
use tolocha_core::redact::SecretUrl;
use tolocha_core::testing::{FakeClock, FakeFetcher, FakeResponse, MemSecretStore, MemStore};

const LIST: &str = "#EXTM3U\n#EXTINF:-1,Uno\nhttp://s/1\n";
const LIST2: &str = "#EXTM3U\n#EXTINF:-1,Dos\nhttp://s/2\n#EXTINF:-1,Tres\nhttp://s/3\n";

struct Env {
    lib: Library,
    store: Arc<MemStore>,
    secrets: Arc<MemSecretStore>,
    fetcher: Arc<FakeFetcher>,
    clock: Arc<FakeClock>,
}

fn env() -> Env {
    let store = Arc::new(MemStore::default());
    let secrets = Arc::new(MemSecretStore::new(SecretBackend::System));
    let fetcher = Arc::new(FakeFetcher::new());
    let clock = Arc::new(FakeClock::new(Timestamp(1_000_000)));
    for (url, body) in [
        ("http://a.tv/a.m3u", LIST),
        ("http://b.tv/b.m3u", LIST2),
        ("http://c.tv/c.m3u?token=s3cr3t", LIST2),
    ] {
        fetcher.respond(url, FakeResponse::body(body));
    }
    let lib = Library::new(
        store.clone(),
        secrets.clone(),
        fetcher.clone(),
        clock.clone(),
    );
    Env {
        lib,
        store,
        secrets,
        fetcher,
        clock,
    }
}

fn add(e: &Env, url: &str, name: &str) -> PlaylistId {
    let new = NewPlaylist::new(PlaylistSource::from_url(SecretUrl::new(url))).named(name);
    let id = e.lib.add(new, &CancelToken::new(), &mut |_| {}).unwrap().id;
    e.clock.advance(Duration::from_secs(60));
    id
}

fn row(e: &Env, id: PlaylistId) -> tolocha_core::ports::StoredPlaylist {
    e.lib
        .playlists()
        .unwrap()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap()
}

#[test]
fn rename_requires_a_unique_valid_name() {
    let e = env();
    let a = add(&e, "http://a.tv/a.m3u", "Casa");
    add(&e, "http://b.tv/b.m3u", "Pueblo");
    assert_eq!(
        e.lib.rename(a, "  PUEBLO "),
        Err(ManageError::DuplicateName)
    );
    assert!(matches!(
        e.lib.rename(a, "   "),
        Err(ManageError::InvalidName(_))
    ));
    e.lib.rename(a, "casa").unwrap();
    assert_eq!(
        row(&e, a).name.as_str(),
        "casa",
        "own name in another case is fine"
    );
    e.lib.rename(a, "Sierra").unwrap();
    assert_eq!(row(&e, a).name.as_str(), "Sierra");
    assert_eq!(
        e.lib.rename(PlaylistId(99), "X"),
        Err(ManageError::NotFound)
    );
}

#[test]
fn editing_the_source_asks_for_a_refresh_and_moves_the_secret() {
    let e = env();
    let a = add(&e, "http://a.tv/a.m3u", "Casa");
    let keep = PlaylistEdit {
        name: "Casa".into(),
        source: None,
        user_agent: Some("UA/2".into()),
        referrer: None,
        refresh: RefreshPolicy::Daily,
        guide: None,
    };
    assert!(
        !e.lib.edit(a, keep).unwrap(),
        "same source: no refresh needed"
    );
    let r = row(&e, a);
    assert_eq!(
        (r.user_agent.as_deref(), r.refresh),
        (Some("UA/2"), RefreshPolicy::Daily)
    );

    let secret = PlaylistEdit {
        name: "Casa".into(),
        source: Some(PlaylistSource::from_url(SecretUrl::new(
            "http://c.tv/c.m3u?token=s3cr3t",
        ))),
        user_agent: None,
        referrer: None,
        refresh: RefreshPolicy::OnStartup,
        guide: None,
    };
    assert!(e.lib.edit(a, secret).unwrap());
    assert!(
        e.secrets.get(SecretId::Playlist(a)).unwrap().is_some(),
        "credentials go to the secret store"
    );
    let StoredSource::Url {
        url, has_secret, ..
    } = row(&e, a).source
    else {
        panic!()
    };
    assert!(
        has_secret && url.is_none(),
        "only the redacted form in the table"
    );
    let loaded = e.lib.load(a, &CancelToken::new(), &mut |_| {}).unwrap();
    assert_eq!(
        loaded.snapshot.channels.len(),
        2,
        "refresh reads the new source"
    );

    let plain = PlaylistEdit {
        name: "Casa".into(),
        source: Some(PlaylistSource::from_url(SecretUrl::new(
            "http://b.tv/b.m3u",
        ))),
        user_agent: None,
        referrer: None,
        refresh: RefreshPolicy::OnStartup,
        guide: None,
    };
    assert!(e.lib.edit(a, plain).unwrap());
    assert!(
        e.secrets.get(SecretId::Playlist(a)).unwrap().is_none(),
        "old secret removed"
    );
    assert_eq!(
        e.fetcher.calls(),
        2,
        "editing never downloads; only add and load do"
    );
}

#[test]
fn deleting_the_active_playlist_activates_the_most_recently_used() {
    let e = env();
    let a = add(&e, "http://a.tv/a.m3u", "A");
    let b = add(&e, "http://b.tv/b.m3u", "B");
    let c = add(&e, "http://c.tv/c.m3u?token=s3cr3t", "C");
    e.lib.activate(a).unwrap();
    e.clock.advance(Duration::from_secs(60));
    e.lib.activate(c).unwrap();
    assert_eq!(e.store.settings().unwrap().active_playlist, Some(c));

    // C is active; A was used more recently than B.
    assert_eq!(e.lib.delete(c).unwrap(), Some(a));
    assert_eq!(e.store.settings().unwrap().active_playlist, Some(a));
    assert!(
        e.secrets.get(SecretId::Playlist(c)).unwrap().is_none(),
        "secret deleted"
    );

    // Deleting a non-active playlist keeps the active one.
    assert_eq!(e.lib.delete(b).unwrap(), Some(a));
    assert_eq!(e.lib.delete(a).unwrap(), None);
    assert_eq!(e.store.settings().unwrap().active_playlist, None);
    assert!(e.lib.playlists().unwrap().is_empty());
}

#[test]
fn personal_data_is_per_playlist_and_deleted_with_it() {
    let e = env();
    let a = add(&e, "http://a.tv/a.m3u", "A");
    let b = add(&e, "http://b.tv/b.m3u", "B");
    let fav = |id| Favorite {
        playlist_id: id,
        key: "name:uno".parse().unwrap(),
        position: 0,
        last_known_name: "Uno".into(),
    };
    e.store.set_favorites(a, &[fav(a)]).unwrap();
    e.store
        .record_play(b, &"name:dos".parse().unwrap(), "Dos", Timestamp(5))
        .unwrap();
    e.store.set_group_hidden(a, "deportes", true).unwrap();
    assert!(e.store.favorites(b).unwrap().is_empty());
    assert!(e.store.history(a).unwrap().is_empty());
    assert!(e.store.hidden_groups(b).unwrap().is_empty());

    e.lib.delete(a).unwrap();
    assert!(e.store.favorites(a).unwrap().is_empty());
    assert!(e.store.hidden_groups(a).unwrap().is_empty());
    assert_eq!(e.store.history(b).unwrap().len(), 1);
}

#[test]
fn set_refresh_policy() {
    let e = env();
    let a = add(&e, "http://a.tv/a.m3u", "A");
    e.lib.set_refresh(a, RefreshPolicy::Never).unwrap();
    assert_eq!(row(&e, a).refresh, RefreshPolicy::Never);
}
