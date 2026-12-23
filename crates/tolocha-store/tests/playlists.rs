//! T028 — playlist CRUD (data-model.md Playlist.id, Playlist.name, Playlist.source).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use tolocha_core::identity::ChannelKey;
use tolocha_core::model::{
    CertificateProblem, Favorite, LoadError, LoadOutcome, PlaylistId, PlaylistName, RefreshPolicy,
    Timestamp,
};
use tolocha_core::ports::{PlaylistDraft, Store, StoreError, StoredSource};
use tolocha_core::redact::{RedactedUrl, SecretUrl};
use tolocha_store::store::SqliteStore;

mod common;

fn draft(name: &str, source: StoredSource) -> PlaylistDraft {
    PlaylistDraft {
        id: None,
        name: PlaylistName::new(name).unwrap(),
        source,
        user_agent: Some("UA/1".into()),
        referrer: None,
        refresh: RefreshPolicy::OnStartup,
        last_used_at: Timestamp(1_000),
        guide_mode: Default::default(),
        guide_custom: None,
    }
}

fn plain_url(raw: &str) -> StoredSource {
    StoredSource::Url {
        url: Some(SecretUrl::new(raw)),
        redacted: RedactedUrl::from_raw(raw),
        has_secret: false,
    }
}

#[test]
fn ids_are_assigned_and_rows_round_trip() {
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let a = store
        .upsert_playlist(&draft("Uno", plain_url("http://h.tv/a.m3u")))
        .unwrap();
    let file = StoredSource::File {
        path: PathBuf::from("/tmp/b.m3u"),
    };
    let b = store.upsert_playlist(&draft("Dos", file.clone())).unwrap();
    let imported = StoredSource::ImportedFile {
        original_name: "c.m3u8".into(),
        stored: PathBuf::from("/data/imports/3.m3u"),
    };
    let c = store
        .upsert_playlist(&draft("Tres", imported.clone()))
        .unwrap();
    assert!(a != b && b != c);

    let rows = store.playlists().unwrap();
    assert_eq!(rows.len(), 3);
    let row_a = rows.iter().find(|p| p.id == a).unwrap();
    assert_eq!(row_a.source, plain_url("http://h.tv/a.m3u"));
    assert_eq!(row_a.user_agent.as_deref(), Some("UA/1"));
    assert_eq!(rows.iter().find(|p| p.id == b).unwrap().source, file);
    assert_eq!(rows.iter().find(|p| p.id == c).unwrap().source, imported);
}

#[test]
fn secret_urls_are_never_written_to_the_database() {
    let dir = common::temp_dir();
    let store = SqliteStore::open(&dir, None).unwrap();
    let raw = "http://host.tv/get.php?username=juan&password=s3cr3t";
    let source = StoredSource::Url {
        url: Some(SecretUrl::new(raw)),
        redacted: RedactedUrl::from_raw(raw),
        has_secret: true,
    };
    let id = store.upsert_playlist(&draft("Secreta", source)).unwrap();
    let row = store
        .playlists()
        .unwrap()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap();
    assert_eq!(
        row.source,
        StoredSource::Url {
            url: None,
            redacted: RedactedUrl::from_raw(raw),
            has_secret: true
        }
    );
    drop(store);
    for entry in std::fs::read_dir(&dir).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("s3cr3t") && !text.contains("juan"));
    }
}

#[test]
fn names_are_unique_case_insensitively_including_non_ascii() {
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let id = store
        .upsert_playlist(&draft("Fútbol", plain_url("http://h.tv/a.m3u")))
        .unwrap();
    assert_eq!(
        store.upsert_playlist(&draft("FÚTBOL", plain_url("http://h.tv/b.m3u"))),
        Err(StoreError::DuplicateName)
    );
    // Renaming a playlist to its own name with other casing is allowed.
    let mut same = draft("FÚTBOL", plain_url("http://h.tv/a.m3u"));
    same.id = Some(id);
    assert_eq!(store.upsert_playlist(&same), Ok(id));
}

#[test]
fn updating_unknown_playlist_fails() {
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let mut d = draft("X", plain_url("http://h.tv/x.m3u"));
    d.id = Some(PlaylistId(99));
    assert_eq!(store.upsert_playlist(&d), Err(StoreError::NotFound));
}

#[test]
fn load_results_and_usage_are_recorded() {
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let id = store
        .upsert_playlist(&draft("Uno", plain_url("http://h.tv/a.m3u")))
        .unwrap();
    let ok = LoadOutcome::Ok {
        channels: 10,
        skipped: 2,
        duplicates: 1,
    };
    store
        .record_load(id, &ok, Some(Timestamp(5)), Some([7; 32]))
        .unwrap();
    let failed = LoadOutcome::Failed {
        reason: LoadError::HttpStatus(404),
        at: Timestamp(9),
    };
    store.record_load(id, &failed, None, None).unwrap();
    store.touch_used(id, Timestamp(42)).unwrap();
    let row = store.playlists().unwrap().remove(0);
    assert_eq!(row.last_attempt, Some(failed));
    assert_eq!(row.last_success_at, Some(Timestamp(5)));
    assert_eq!(row.content_hash, Some([7; 32]));
    assert_eq!(row.last_used_at, Timestamp(42));
}

#[test]
fn every_load_error_round_trips() {
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let id = store
        .upsert_playlist(&draft("Uno", plain_url("http://h.tv/a.m3u")))
        .unwrap();
    for reason in [
        LoadError::Unreachable,
        LoadError::Timeout,
        LoadError::HttpStatus(503),
        LoadError::NotM3u {
            looks_like_stream: true,
        },
        LoadError::NotM3u {
            looks_like_stream: false,
        },
        LoadError::Empty,
        LoadError::Io,
        LoadError::Cancelled,
        LoadError::Certificate(CertificateProblem::Expired),
        LoadError::Certificate(CertificateProblem::UnknownIssuer),
        LoadError::Certificate(CertificateProblem::NameMismatch),
        LoadError::Certificate(CertificateProblem::Other),
    ] {
        let outcome = LoadOutcome::Failed {
            reason,
            at: Timestamp(3),
        };
        store.record_load(id, &outcome, None, None).unwrap();
        assert_eq!(store.playlists().unwrap()[0].last_attempt, Some(outcome));
    }
}

#[test]
fn delete_cascades_to_dependent_rows() {
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let id = store
        .upsert_playlist(&draft("Uno", plain_url("http://h.tv/a.m3u")))
        .unwrap();
    let key = ChannelKey::Id("la1.es".into());
    store
        .set_favorites(
            id,
            &[Favorite {
                playlist_id: id,
                key: key.clone(),
                position: 0,
                last_known_name: "La 1".into(),
            }],
        )
        .unwrap();
    store.record_play(id, &key, "La 1", Timestamp(1)).unwrap();
    store.set_group_hidden(id, "deportes", true).unwrap();
    store.delete_playlist(id).unwrap();
    assert!(store.playlists().unwrap().is_empty());
    assert!(store.favorites(id).unwrap().is_empty());
    assert!(store.history(id).unwrap().is_empty());
    assert!(store.hidden_groups(id).unwrap().is_empty());
    assert_eq!(store.delete_playlist(id), Err(StoreError::NotFound));
}

/// Specification 005: the guide of a playlist is stored like its address, and an address with
/// credentials never reaches the database.
#[test]
fn guide_columns_round_trip() {
    use tolocha_core::guide::{GuideError, GuideOutcome, GuideSummary};
    use tolocha_core::model::GuideMode;
    use tolocha_core::ports::{GuideInfo, StoredUrl};

    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let mut d = draft("Uno", plain_url("http://h.tv/a.m3u"));
    d.guide_mode = GuideMode::Custom;
    d.guide_custom = Some(StoredUrl {
        url: Some(SecretUrl::new("http://g.tv/x.xml?password=p4ss")),
        redacted: RedactedUrl::from_raw("http://g.tv/x.xml?password=p4ss"),
        has_secret: true,
    });
    let id = store.upsert_playlist(&d).unwrap();
    let guide = store.playlists().unwrap().remove(0).guide;
    assert_eq!(guide.mode, GuideMode::Custom);
    let custom = guide.custom.unwrap();
    assert!(custom.has_secret && custom.url.is_none());
    assert!(!custom.redacted.as_str().contains("p4ss"));
    assert_eq!(guide.declared, None);

    let declared = StoredUrl {
        url: Some(SecretUrl::new("http://g.tv/d.xml")),
        redacted: RedactedUrl::from_raw("http://g.tv/d.xml"),
        has_secret: false,
    };
    store.set_declared_guide(id, Some(&declared)).unwrap();
    store.set_guide_mode(id, GuideMode::Auto).unwrap();
    for outcome in [
        GuideOutcome::Ok(GuideSummary {
            channels: 3,
            programmes: 40,
            discarded: 2,
            truncated: true,
        }),
        GuideOutcome::Failed(GuideError::HttpStatus(503)),
        GuideOutcome::Failed(GuideError::Certificate(CertificateProblem::Expired)),
        GuideOutcome::Failed(GuideError::NoMatch),
        GuideOutcome::Failed(GuideError::UnsupportedFormat),
        GuideOutcome::Failed(GuideError::NoSpace),
    ] {
        let info = GuideInfo {
            success_at: Some(Timestamp(5)),
            outcome: Some(outcome),
            attempted_at: Some(Timestamp(9)),
            attempts: 2,
            ..GuideInfo::default()
        };
        store.record_guide(id, &info).unwrap();
        let guide = store.playlists().unwrap().remove(0).guide;
        assert_eq!(guide.outcome, Some(outcome));
        assert_eq!(
            (guide.success_at, guide.attempted_at, guide.attempts),
            (Some(Timestamp(5)), Some(Timestamp(9)), 2)
        );
        assert_eq!(guide.declared.as_ref(), Some(&declared));
    }
    store.set_declared_guide(id, None).unwrap();
    assert_eq!(store.playlists().unwrap().remove(0).guide.declared, None);
}
