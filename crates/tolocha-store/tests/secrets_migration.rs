//! T015, T016 — migration of `secrets.json` to the system store (research.md R-24; FR-007).
//!
//! The states of `data-model.md` ("Credencial protegida"): only file → migrating → only system.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use keyring_core::mock::{Cred, Store as MockStore};
use keyring_core::{CredentialStore, Entry};
use tolocha_core::model::PlaylistId;
use tolocha_core::ports::{SecretBackend, SecretId, SecretStore};
use tolocha_core::redact::SecretUrl;
use tolocha_store::secrets::{
    OwnerOnlyFile, SECRETS_FILE, SystemSecretStore, migrate_file_to_system, open_secret_store,
};

mod common;

const URL_1: &str = "http://h.example/get.php?username=juan&password=s3cr3t";
const URL_2: &str = "http://other.example/list.m3u?token=abc";
const SERVICE: &str = "io.github.izquierdojl.tolochaiptv";

fn mock() -> Arc<MockStore> {
    MockStore::new().unwrap()
}

fn as_store(mock: &Arc<MockStore>) -> Arc<CredentialStore> {
    mock.clone()
}

/// A `secrets.json` with the two playlists.
fn legacy_file(dir: &std::path::Path) -> OwnerOnlyFile {
    let file = OwnerOnlyFile::open(dir);
    file.put(SecretId::Playlist(PlaylistId(1)), &SecretUrl::new(URL_1))
        .unwrap();
    file.put(SecretId::Playlist(PlaylistId(2)), &SecretUrl::new(URL_2))
        .unwrap();
    file
}

/// Makes the next write of the secret of `id` in `store` fail.
fn fail_next_write(store: &Arc<MockStore>, id: u32) {
    let entry = Entry::new_in_store(&as_store(store), SERVICE, &format!("playlist-{id}")).unwrap();
    let cred: &Cred = entry.as_any().downcast_ref().unwrap();
    cred.set_error(keyring_core::Error::NoStorageAccess("injected".into()));
}

#[test]
fn nothing_to_migrate_without_a_file() {
    let dir = common::temp_dir();
    let system = SystemSecretStore::new(as_store(&mock()));
    let report = migrate_file_to_system(&OwnerOnlyFile::open(&dir), &system);
    assert_eq!((report.migrated, report.failed), (0, 0));
    assert!(!dir.join(SECRETS_FILE).exists());
}

#[test]
fn an_empty_file_is_removed() {
    let dir = common::temp_dir();
    std::fs::write(dir.join(SECRETS_FILE), b"{}").unwrap();
    let system = SystemSecretStore::new(as_store(&mock()));
    let report = migrate_file_to_system(&OwnerOnlyFile::open(&dir), &system);
    assert_eq!((report.migrated, report.failed), (0, 0));
    assert!(!dir.join(SECRETS_FILE).exists());
}

#[test]
fn an_unreadable_file_is_left_alone() {
    // It holds nothing the app can use, but it is not ours to delete.
    let dir = common::temp_dir();
    std::fs::write(dir.join(SECRETS_FILE), b"not json").unwrap();
    let system = SystemSecretStore::new(as_store(&mock()));
    let report = migrate_file_to_system(&OwnerOnlyFile::open(&dir), &system);
    assert_eq!((report.migrated, report.failed), (0, 0));
    assert!(dir.join(SECRETS_FILE).exists());
}

#[test]
fn several_secrets_move_and_the_file_goes() {
    let dir = common::temp_dir();
    let file = legacy_file(&dir);
    let system = SystemSecretStore::new(as_store(&mock()));
    let report = migrate_file_to_system(&file, &system);
    assert_eq!((report.migrated, report.failed), (2, 0));
    assert!(!dir.join(SECRETS_FILE).exists(), "no copy in clear is left");
    assert_eq!(
        system
            .get(SecretId::Playlist(PlaylistId(1)))
            .unwrap()
            .unwrap()
            .expose(),
        URL_1
    );
    assert_eq!(
        system
            .get(SecretId::Playlist(PlaylistId(2)))
            .unwrap()
            .unwrap()
            .expose(),
        URL_2
    );
}

#[test]
fn a_failure_in_the_middle_keeps_the_whole_file() {
    let dir = common::temp_dir();
    let file = legacy_file(&dir);
    let mock = mock();
    fail_next_write(&mock, 2);
    let system = SystemSecretStore::new(as_store(&mock));

    let report = migrate_file_to_system(&file, &system);
    assert_eq!((report.migrated, report.failed), (1, 1));
    // Nothing is lost: both secrets are still in the file...
    assert_eq!(
        file.get(SecretId::Playlist(PlaylistId(1)))
            .unwrap()
            .unwrap()
            .expose(),
        URL_1
    );
    assert_eq!(
        file.get(SecretId::Playlist(PlaylistId(2)))
            .unwrap()
            .unwrap()
            .expose(),
        URL_2
    );
    // ...and the one that did move is already in the system, not duplicated elsewhere.
    assert_eq!(
        system
            .get(SecretId::Playlist(PlaylistId(1)))
            .unwrap()
            .unwrap()
            .expose(),
        URL_1
    );
    assert_eq!(system.get(SecretId::Playlist(PlaylistId(2))).unwrap(), None);

    // The next start retries what is left, and finishes.
    let report = migrate_file_to_system(&file, &system);
    assert_eq!((report.migrated, report.failed), (2, 0));
    assert!(!dir.join(SECRETS_FILE).exists());
    assert_eq!(
        system
            .get(SecretId::Playlist(PlaylistId(2)))
            .unwrap()
            .unwrap()
            .expose(),
        URL_2
    );
}

#[test]
fn migrating_twice_changes_nothing() {
    let dir = common::temp_dir();
    let file = legacy_file(&dir);
    let system = SystemSecretStore::new(as_store(&mock()));
    migrate_file_to_system(&file, &system);
    let again = migrate_file_to_system(&file, &system);
    assert_eq!((again.migrated, again.failed), (0, 0));
    assert_eq!(
        system
            .get(SecretId::Playlist(PlaylistId(1)))
            .unwrap()
            .unwrap()
            .expose(),
        URL_1
    );
}

#[test]
fn opening_the_store_migrates_when_the_system_answers() {
    let dir = common::temp_dir();
    legacy_file(&dir);
    let store = open_secret_store(&dir, Some(as_store(&mock())));
    assert_eq!(store.kind(), SecretBackend::System);
    assert!(!dir.join(SECRETS_FILE).exists());
    assert_eq!(
        store
            .get(SecretId::Playlist(PlaylistId(1)))
            .unwrap()
            .unwrap()
            .expose(),
        URL_1
    );
}

#[test]
fn without_a_system_store_the_file_is_untouched() {
    let dir = common::temp_dir();
    legacy_file(&dir);
    let store = open_secret_store(&dir, None);
    assert_eq!(store.kind(), SecretBackend::OwnerOnlyFile);
    assert_eq!(
        store
            .get(SecretId::Playlist(PlaylistId(2)))
            .unwrap()
            .unwrap()
            .expose(),
        URL_2
    );
}

// ---- T016: while the file remains (state "migrating") ----

#[test]
fn while_migrating_get_asks_the_system_first_and_then_the_file() {
    let dir = common::temp_dir();
    legacy_file(&dir);
    let mock = mock();
    fail_next_write(&mock, 2);
    let store = open_secret_store(&dir, Some(as_store(&mock)));
    assert_eq!(store.kind(), SecretBackend::System);
    assert!(
        dir.join(SECRETS_FILE).exists(),
        "the failed one is still there"
    );

    // 1 was moved; 2 only exists in the file.
    assert_eq!(
        store
            .get(SecretId::Playlist(PlaylistId(1)))
            .unwrap()
            .unwrap()
            .expose(),
        URL_1
    );
    assert_eq!(
        store
            .get(SecretId::Playlist(PlaylistId(2)))
            .unwrap()
            .unwrap()
            .expose(),
        URL_2
    );
    // Unknown ones are not found anywhere.
    assert_eq!(store.get(SecretId::Playlist(PlaylistId(3))).unwrap(), None);
}

#[test]
fn while_migrating_put_goes_to_the_system_and_drops_the_file_entry() {
    let dir = common::temp_dir();
    legacy_file(&dir);
    let mock = mock();
    fail_next_write(&mock, 2);
    let store = open_secret_store(&dir, Some(as_store(&mock)));

    let newer = "http://other.example/list.m3u?token=new";
    store
        .put(SecretId::Playlist(PlaylistId(2)), &SecretUrl::new(newer))
        .unwrap();
    assert_eq!(
        store
            .get(SecretId::Playlist(PlaylistId(2)))
            .unwrap()
            .unwrap()
            .expose(),
        newer
    );
    // The stale copy in clear is gone from the file.
    assert_eq!(
        OwnerOnlyFile::open(&dir)
            .get(SecretId::Playlist(PlaylistId(2)))
            .unwrap(),
        None
    );
}

#[test]
fn while_migrating_delete_removes_both() {
    let dir = common::temp_dir();
    legacy_file(&dir);
    let mock = mock();
    fail_next_write(&mock, 2);
    let store = open_secret_store(&dir, Some(as_store(&mock)));

    store.delete(SecretId::Playlist(PlaylistId(2))).unwrap();
    store.delete(SecretId::Playlist(PlaylistId(1))).unwrap();
    assert_eq!(store.get(SecretId::Playlist(PlaylistId(1))).unwrap(), None);
    assert_eq!(store.get(SecretId::Playlist(PlaylistId(2))).unwrap(), None);
    assert!(
        !dir.join(SECRETS_FILE).exists()
            || OwnerOnlyFile::open(&dir)
                .get(SecretId::Playlist(PlaylistId(2)))
                .unwrap()
                .is_none()
    );
}
