//! T053 — secret store backends (research.md R-10; FR-046).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::model::PlaylistId;
use tolocha_core::ports::{SecretBackend, SecretId, SecretStore};
use tolocha_core::redact::SecretUrl;
use tolocha_store::secrets::{OwnerOnlyFile, SECRETS_FILE, open_secret_store};

mod common;

const URL: &str = "http://h.example/get.php?username=juan&password=s3cr3t";

#[test]
fn owner_only_file_round_trip_and_persistence() {
    let dir = common::temp_dir();
    let store = OwnerOnlyFile::open(&dir);
    assert_eq!(store.kind(), SecretBackend::OwnerOnlyFile);
    assert_eq!(store.get(SecretId::Playlist(PlaylistId(1))).unwrap(), None);
    assert!(
        !dir.join(SECRETS_FILE).exists(),
        "nothing is written until a secret exists"
    );

    store
        .put(SecretId::Playlist(PlaylistId(1)), &SecretUrl::new(URL))
        .unwrap();
    store
        .put(
            SecretId::Playlist(PlaylistId(2)),
            &SecretUrl::new("http://other/?token=x"),
        )
        .unwrap();
    let reopened = OwnerOnlyFile::open(&dir);
    assert_eq!(
        reopened
            .get(SecretId::Playlist(PlaylistId(1)))
            .unwrap()
            .unwrap()
            .expose(),
        URL
    );

    reopened.delete(SecretId::Playlist(PlaylistId(1))).unwrap();
    reopened.delete(SecretId::Playlist(PlaylistId(1))).unwrap(); // deleting twice is fine
    assert_eq!(
        OwnerOnlyFile::open(&dir)
            .get(SecretId::Playlist(PlaylistId(1)))
            .unwrap(),
        None
    );
    assert!(
        OwnerOnlyFile::open(&dir)
            .get(SecretId::Playlist(PlaylistId(2)))
            .unwrap()
            .is_some()
    );
}

#[cfg(unix)]
#[test]
fn owner_only_file_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = common::temp_dir();
    OwnerOnlyFile::open(&dir)
        .put(SecretId::Playlist(PlaylistId(1)), &SecretUrl::new(URL))
        .unwrap();
    let mode = std::fs::metadata(dir.join(SECRETS_FILE))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn corrupt_file_reads_as_empty_and_is_replaced() {
    let dir = common::temp_dir();
    std::fs::write(dir.join(SECRETS_FILE), b"not json").unwrap();
    let store = OwnerOnlyFile::open(&dir);
    assert_eq!(store.get(SecretId::Playlist(PlaylistId(1))).unwrap(), None);
    store
        .put(SecretId::Playlist(PlaylistId(1)), &SecretUrl::new(URL))
        .unwrap();
    assert!(
        store
            .get(SecretId::Playlist(PlaylistId(1)))
            .unwrap()
            .is_some()
    );
}

#[test]
fn backend_selection() {
    // Without a system store → owner-only file.
    let dir = common::temp_dir();
    assert_eq!(
        open_secret_store(&dir, None).kind(),
        SecretBackend::OwnerOnlyFile
    );

    // With a working system store → system (keyring-core's mock store stands in for it).
    let store = open_secret_store(&dir, Some(keyring_core::mock::Store::new().unwrap()));
    assert_eq!(store.kind(), SecretBackend::System);
    store
        .put(SecretId::Playlist(PlaylistId(9)), &SecretUrl::new(URL))
        .unwrap();
    assert_eq!(
        store
            .get(SecretId::Playlist(PlaylistId(9)))
            .unwrap()
            .unwrap()
            .expose(),
        URL
    );
    store.delete(SecretId::Playlist(PlaylistId(9))).unwrap();
    assert_eq!(store.get(SecretId::Playlist(PlaylistId(9))).unwrap(), None);
    store.delete(SecretId::Playlist(PlaylistId(9))).unwrap();
    assert!(
        !dir.join(SECRETS_FILE).exists(),
        "the fallback file is not touched"
    );
}

/// Specification 005: the names already stored do not change, and a playlist has three.
#[test]
fn each_secret_has_its_own_name() {
    let id = PlaylistId(7);
    assert_eq!(SecretId::Playlist(id).name(), "7");
    assert_eq!(SecretId::Guide(id).name(), "7-guide");
    assert_eq!(SecretId::DeclaredGuide(id).name(), "7-declared-guide");
    assert_eq!(SecretId::Identity.name(), "identity");
    let dir = common::temp_dir();
    let store = OwnerOnlyFile::open(&dir);
    for (n, secret) in SecretId::of_playlist(id).into_iter().enumerate() {
        store
            .put(secret, &SecretUrl::new(format!("http://x/{n}")))
            .unwrap();
    }
    for (n, secret) in SecretId::of_playlist(id).into_iter().enumerate() {
        let kept = store.get(secret).unwrap().unwrap();
        assert_eq!(kept.expose(), format!("http://x/{n}"));
    }
}
