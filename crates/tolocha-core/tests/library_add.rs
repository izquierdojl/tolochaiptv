//! T046 — `Library` add and load (data-model.md Playlist.source, Playlist.name; FR-001…FR-010).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tolocha_core::library::{AddError, Library, LoadProgress, NewPlaylist};
use tolocha_core::model::{
    CertificateProblem, LoadError, LoadOutcome, PlaylistSource, RefreshPolicy, Timestamp,
};
use tolocha_core::ports::{
    CancelToken, FetchError, SecretBackend, SecretError, SecretId, SecretStore, Store, StoredSource,
};
use tolocha_core::redact::SecretUrl;
use tolocha_core::testing::{FakeClock, FakeFetcher, FakeResponse, MemSecretStore, MemStore};

const LIST: &str = "#EXTM3U\n#EXTINF:-1 group-title=\"G\",Uno\nhttp://s/1\n#EXTINF:-1,Dos\nhttp://s/2\n#EXTINF:-1,Rota\n";
const LIST2: &str = "#EXTM3U\n#EXTINF:-1,Tres\nhttp://s/3\n";

struct Env {
    lib: Library,
    store: Arc<MemStore>,
    secrets: Arc<MemSecretStore>,
    fetcher: Arc<FakeFetcher>,
}

fn env(backend: SecretBackend) -> Env {
    let store = Arc::new(MemStore::default());
    let secrets = Arc::new(MemSecretStore::new(backend));
    let fetcher = Arc::new(FakeFetcher::new());
    let clock = Arc::new(FakeClock::new(Timestamp(1_000_000)));
    let lib = Library::new(store.clone(), secrets.clone(), fetcher.clone(), clock);
    Env {
        lib,
        store,
        secrets,
        fetcher,
    }
}

fn url(raw: &str) -> NewPlaylist {
    NewPlaylist::new(PlaylistSource::from_url(SecretUrl::new(raw)))
}

fn add(e: &Env, new: NewPlaylist) -> Result<tolocha_core::library::Added, AddError> {
    e.lib.add(new, &CancelToken::new(), &mut |_| {})
}

fn temp_file(name: &str, content: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tolocha-lib-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, content).unwrap();
    path
}

#[test]
fn add_by_url_persists_playlist_and_snapshot() {
    let e = env(SecretBackend::System);
    e.fetcher.respond(
        "http://www.tv.example:8080/list.m3u",
        FakeResponse::body(LIST),
    );
    let added = add(&e, url("http://www.tv.example:8080/list.m3u")).unwrap();
    assert_eq!(added.snapshot.channels.len(), 2);
    assert_eq!(
        added.outcome,
        LoadOutcome::Ok {
            channels: 2,
            skipped: 1,
            duplicates: 0
        }
    );
    assert!(!added.show_insecure_secret_warning);

    let row = e.store.playlists().unwrap().remove(0);
    assert_eq!(row.id, added.id);
    assert_eq!(row.name.as_str(), "tv.example", "proposed from the domain");
    assert_eq!(row.refresh, RefreshPolicy::OnStartup);
    assert_eq!(row.last_success_at, Some(Timestamp(1_000_000)));
    assert!(row.content_hash.is_some());
    assert!(matches!(
        row.source,
        StoredSource::Url {
            url: Some(_),
            has_secret: false,
            ..
        }
    ));
    assert_eq!(
        e.store.load_snapshot(added.id).unwrap().as_ref(),
        Some(&*added.snapshot)
    );
    assert_eq!(e.secrets.get(SecretId::Playlist(added.id)).unwrap(), None);
}

#[test]
fn add_by_file_and_imported_file() {
    let e = env(SecretBackend::System);
    let path = temp_file("Mis canales.m3u", LIST);
    let added = add(
        &e,
        NewPlaylist::new(PlaylistSource::File { path: path.clone() }),
    )
    .unwrap();
    let row = e.store.playlists().unwrap().remove(0);
    assert_eq!(row.name.as_str(), "Mis canales");
    assert_eq!(row.refresh, RefreshPolicy::Never);
    assert_eq!(row.source, StoredSource::File { path });
    assert_eq!(added.snapshot.channels.len(), 2);

    let stored = temp_file("7.m3u", LIST2);
    let imported = PlaylistSource::ImportedFile {
        original_name: "familia.m3u8".into(),
        stored: stored.clone(),
    };
    let added = add(&e, NewPlaylist::new(imported)).unwrap();
    let row = e
        .store
        .playlists()
        .unwrap()
        .into_iter()
        .find(|p| p.id == added.id)
        .unwrap();
    assert_eq!(row.name.as_str(), "familia");
    assert_eq!(
        row.source,
        StoredSource::ImportedFile {
            original_name: "familia.m3u8".into(),
            stored
        }
    );
    assert_eq!(e.fetcher.calls(), 0, "local files never touch the network");
}

#[test]
fn duplicate_names_are_rejected_case_insensitively_and_proposals_are_made_unique() {
    let e = env(SecretBackend::System);
    e.fetcher
        .respond("http://a.example/l.m3u", FakeResponse::body(LIST));
    e.fetcher
        .respond("http://a.example/m.m3u", FakeResponse::body(LIST2));
    add(&e, url("http://a.example/l.m3u").named("Fútbol")).unwrap();
    let err = add(&e, url("http://a.example/m.m3u").named("FÚTBOL")).unwrap_err();
    assert_eq!(err, AddError::DuplicateName);
    assert!(matches!(
        add(&e, url("http://a.example/m.m3u").named("   ")),
        Err(AddError::InvalidName(_))
    ));

    add(&e, url("http://a.example/l.m3u")).unwrap();
    add(&e, url("http://a.example/m.m3u")).unwrap();
    let mut names: Vec<String> = e
        .store
        .playlists()
        .unwrap()
        .into_iter()
        .map(|p| p.name.as_str().to_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["Fútbol", "a.example", "a.example (2)"]);
}

#[test]
fn headers_are_sent_and_stored() {
    let e = env(SecretBackend::System);
    e.fetcher
        .respond("http://h.example/l.m3u", FakeResponse::body(LIST));
    let mut new = url("http://h.example/l.m3u");
    new.user_agent = Some("Box/1".into());
    new.referrer = Some("http://ref.example/".into());
    add(&e, new).unwrap();
    let req = e.fetcher.requests().remove(0);
    assert_eq!(req.user_agent.as_deref(), Some("Box/1"));
    assert_eq!(req.referrer.as_deref(), Some("http://ref.example/"));
    assert_eq!(
        e.store.playlists().unwrap()[0].user_agent.as_deref(),
        Some("Box/1")
    );
}

#[test]
fn progress_is_reported() {
    let e = env(SecretBackend::System);
    let body = LIST.repeat(200);
    e.fetcher.respond(
        "http://p.example/l.m3u",
        FakeResponse::Body {
            bytes: body.clone().into_bytes(),
            chunk: 512,
            delay: Duration::ZERO,
        },
    );
    let mut seen: Vec<LoadProgress> = Vec::new();
    e.lib
        .add(
            url("http://p.example/l.m3u"),
            &CancelToken::new(),
            &mut |p| seen.push(p),
        )
        .unwrap();
    assert!(seen.len() > 1);
    assert!(seen.windows(2).all(|w| w[0].bytes <= w[1].bytes));
    assert_eq!(seen.last().unwrap().bytes, body.len() as u64);
}

#[test]
fn cancel_stops_loading_and_persists_nothing() {
    let e = env(SecretBackend::System);
    e.fetcher.respond(
        "http://c.example/l.m3u",
        FakeResponse::Body {
            bytes: LIST.repeat(100).into_bytes(),
            chunk: 64,
            delay: Duration::ZERO,
        },
    );
    let cancel = CancelToken::new();
    let result = e.lib.add(url("http://c.example/l.m3u"), &cancel, &mut |p| {
        if p.bytes > 256 {
            cancel.cancel();
        }
    });
    assert_eq!(result.unwrap_err(), AddError::Load(LoadError::Cancelled));
    assert!(e.store.playlists().unwrap().is_empty());
}

#[test]
fn failed_add_reports_and_persists_nothing() {
    let e = env(SecretBackend::System);
    e.fetcher.respond(
        "http://f.example/404",
        FakeResponse::Error(FetchError::HttpStatus(404)),
    );
    e.fetcher.respond(
        "http://f.example/html",
        FakeResponse::body("<!DOCTYPE html><html></html>"),
    );
    assert_eq!(
        add(&e, url("http://f.example/404")).unwrap_err(),
        AddError::Load(LoadError::HttpStatus(404))
    );
    assert_eq!(
        add(&e, url("http://f.example/html")).unwrap_err(),
        AddError::Load(LoadError::NotM3u {
            looks_like_stream: false
        })
    );
    assert_eq!(
        add(&e, url("http://f.example/missing")).unwrap_err(),
        AddError::Load(LoadError::Unreachable)
    );
    let missing = NewPlaylist::new(PlaylistSource::File {
        path: PathBuf::from("/nonexistent/x.m3u"),
    });
    assert_eq!(add(&e, missing).unwrap_err(), AddError::Load(LoadError::Io));
    assert!(e.store.playlists().unwrap().is_empty());
}

#[test]
fn reload_failure_keeps_previous_snapshot() {
    let e = env(SecretBackend::System);
    e.fetcher
        .respond("http://r.example/l.m3u", FakeResponse::body(LIST));
    let added = add(&e, url("http://r.example/l.m3u")).unwrap();
    e.fetcher.respond(
        "http://r.example/l.m3u",
        FakeResponse::Error(FetchError::Timeout),
    );
    let err = e
        .lib
        .load(added.id, &CancelToken::new(), &mut |_| {})
        .unwrap_err();
    assert_eq!(err, LoadError::Timeout);
    let row = e.store.playlists().unwrap().remove(0);
    assert!(matches!(
        row.last_attempt,
        Some(LoadOutcome::Failed {
            reason: LoadError::Timeout,
            ..
        })
    ));
    assert_eq!(row.last_success_at, Some(Timestamp(1_000_000)));
    assert_eq!(
        e.lib.cached_snapshot(added.id).unwrap().as_deref(),
        Some(&*added.snapshot)
    );
}

#[test]
fn reload_with_same_content_is_unchanged_and_new_content_is_published() {
    let e = env(SecretBackend::System);
    e.fetcher
        .respond("http://u.example/l.m3u", FakeResponse::body(LIST));
    let added = add(&e, url("http://u.example/l.m3u")).unwrap();
    let same = e
        .lib
        .load(added.id, &CancelToken::new(), &mut |_| {})
        .unwrap();
    assert!(!same.changed);
    e.fetcher
        .respond("http://u.example/l.m3u", FakeResponse::body(LIST2));
    let new = e
        .lib
        .load(added.id, &CancelToken::new(), &mut |_| {})
        .unwrap();
    assert!(new.changed);
    assert_eq!(new.snapshot.channels[0].name, "Tres");
    assert_eq!(
        e.store.load_snapshot(added.id).unwrap().unwrap().channels[0].name,
        "Tres"
    );
}

#[test]
fn credentials_go_to_the_secret_store_only() {
    let e = env(SecretBackend::System);
    let raw = "http://x.example/get.php?username=juan&password=s3cr3t&type=m3u";
    e.fetcher.respond(raw, FakeResponse::body(LIST));
    let added = add(&e, url(raw)).unwrap();
    let row = e.store.playlists().unwrap().remove(0);
    match &row.source {
        StoredSource::Url {
            url,
            redacted,
            has_secret,
        } => {
            assert!(url.is_none() && *has_secret);
            assert!(!redacted.as_str().contains("s3cr3t"));
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(!format!("{row:?}").contains("s3cr3t"));
    assert_eq!(
        e.secrets
            .get(SecretId::Playlist(added.id))
            .unwrap()
            .unwrap()
            .expose(),
        raw
    );
    // Reloading resolves the URL from the secret store.
    e.lib
        .load(added.id, &CancelToken::new(), &mut |_| {})
        .unwrap();
    assert_eq!(e.fetcher.requests().last().unwrap().url.expose(), raw);
    // Removing deletes the secret too.
    e.lib.remove(added.id).unwrap();
    assert_eq!(e.secrets.get(SecretId::Playlist(added.id)).unwrap(), None);
}

#[test]
fn insecure_fallback_warns_only_once() {
    let e = env(SecretBackend::OwnerOnlyFile);
    let raw = "http://x.example/live/u/p/1.m3u?token=abc";
    e.fetcher.respond(raw, FakeResponse::body(LIST));
    assert!(add(&e, url(raw)).unwrap().show_insecure_secret_warning);
    assert!(!add(&e, url(raw)).unwrap().show_insecure_secret_warning);
    assert!(e.store.settings().unwrap().insecure_secret_warning_shown);
}

/// T017, FR-008: when the secret store fails, the playlist is not saved with its credentials
/// in the clear, and the user is told.
#[test]
fn a_secret_store_that_fails_rejects_the_playlist_and_keeps_nothing() {
    let store = Arc::new(MemStore::default());
    let secrets = Arc::new(MemSecretStore::failing(SecretBackend::System));
    let fetcher = Arc::new(FakeFetcher::new());
    let clock = Arc::new(FakeClock::new(Timestamp(1_000_000)));
    let lib = Library::new(store.clone(), secrets.clone(), fetcher.clone(), clock);
    let raw = "http://x.example/live/juan/s3cr3t/1.m3u";
    fetcher.respond(raw, FakeResponse::body(LIST));

    let result = lib.add(url(raw), &CancelToken::new(), &mut |_| {});

    assert!(matches!(
        result,
        Err(AddError::Secret(SecretError::Unavailable))
    ));
    assert!(store.playlists().unwrap().is_empty(), "no playlist is left");
}

/// T024, FR-010: a refused certificate is its own failure, nothing is downloaded or saved, and
/// the copy that was already there stays.
#[test]
fn a_refused_certificate_is_reported_and_keeps_what_was_saved() {
    let e = env(SecretBackend::System);
    e.fetcher.respond(
        "https://bad.example/l.m3u",
        FakeResponse::Error(FetchError::Certificate(CertificateProblem::UnknownIssuer)),
    );
    let refused = LoadError::Certificate(CertificateProblem::UnknownIssuer);
    assert_eq!(
        add(&e, url("https://bad.example/l.m3u")).unwrap_err(),
        AddError::Load(refused.clone())
    );
    assert!(e.store.playlists().unwrap().is_empty());

    // A playlist that was fine and whose server now shows a bad certificate.
    e.fetcher
        .respond("https://ok.example/l.m3u", FakeResponse::body(LIST));
    let added = add(&e, url("https://ok.example/l.m3u")).unwrap();
    e.fetcher.respond(
        "https://ok.example/l.m3u",
        FakeResponse::Error(FetchError::Certificate(CertificateProblem::Expired)),
    );
    let err = e
        .lib
        .load(added.id, &CancelToken::new(), &mut |_| {})
        .unwrap_err();
    assert_eq!(err, LoadError::Certificate(CertificateProblem::Expired));
    let row = e.store.playlists().unwrap().remove(0);
    assert!(matches!(
        row.last_attempt,
        Some(LoadOutcome::Failed {
            reason: LoadError::Certificate(CertificateProblem::Expired),
            ..
        })
    ));
    assert_eq!(
        e.lib.cached_snapshot(added.id).unwrap().as_deref(),
        Some(&*added.snapshot)
    );
}

/// A refused certificate is a broken source, not a passing network problem: the user is told
/// when a background refresh runs into it.
#[test]
fn a_refused_certificate_is_announced() {
    assert!(tolocha_core::refresh::announce_failure(
        &LoadError::Certificate(CertificateProblem::NameMismatch)
    ));
}
