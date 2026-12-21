//! Secret store backends (research.md R-10; FR-046): the system keyring through `keyring-core`,
//! or a file readable only by its owner when no keyring is available.
//!
//! The platform keyring store (D-Bus Secret Service, Windows Credential Manager, Android
//! Keystore) is built by `tolocha-app` and handed to [`open_secret_store`].

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use keyring_core::{CredentialStore, Entry};
use tolocha_core::model::PlaylistId;
use tolocha_core::ports::{SecretBackend, SecretError, SecretStore};
use tolocha_core::redact::SecretUrl;

pub const SECRETS_FILE: &str = "secrets.json";
const SERVICE: &str = "io.github.izquierdojl.tolochaiptv";

/// Uses the system keyring when it answers a write/read/delete probe; otherwise the
/// owner-only file in `data_dir`.
///
/// With a working keyring, the secrets that an earlier run left in `secrets.json` are moved into
/// it (research.md R-24). If some could not be moved, the file stays and is still read until the
/// next start retries.
pub fn open_secret_store(
    data_dir: &Path,
    system: Option<Arc<CredentialStore>>,
) -> Arc<dyn SecretStore> {
    if let Some(store) = system {
        let system = SystemSecretStore::new(store);
        if system.probe() {
            let file = OwnerOnlyFile::open(data_dir);
            let report = migrate_file_to_system(&file, &system);
            if report.migrated > 0 || report.failed > 0 {
                log::info!(
                    "secrets moved to the system store: {} moved, {} failed",
                    report.migrated,
                    report.failed
                );
            }
            return if report.failed > 0 {
                Arc::new(Migrating { system, file })
            } else {
                Arc::new(system)
            };
        }
    }
    Arc::new(OwnerOnlyFile::open(data_dir))
}

/// The keyring of the system (Secret Service, Credential Manager, Android Keystore), through
/// `keyring-core`.
#[derive(Clone)]
pub struct SystemSecretStore {
    store: Arc<CredentialStore>,
}

impl std::fmt::Debug for SystemSecretStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SystemSecretStore").finish_non_exhaustive()
    }
}

impl SystemSecretStore {
    pub fn new(store: Arc<CredentialStore>) -> Self {
        Self { store }
    }

    /// Whether the keyring answers a write, a read and a delete.
    fn probe(&self) -> bool {
        let Ok(entry) = self.entry_for("probe") else {
            return false;
        };
        let ok =
            entry.set_password("probe").is_ok() && entry.get_password().is_ok_and(|p| p == "probe");
        let _ = entry.delete_credential();
        ok
    }

    fn entry_for(&self, name: &str) -> Result<Entry, SecretError> {
        Entry::new_in_store(&self.store, SERVICE, name).map_err(keyring_error)
    }

    fn entry(&self, id: PlaylistId) -> Result<Entry, SecretError> {
        self.entry_for(&entry_name(&id.0.to_string()))
    }
}

/// How the keyring names the secret of a playlist, given its key in `secrets.json`.
fn entry_name(key: &str) -> String {
    format!("playlist-{key}")
}

/// Never includes the error's own text: some variants carry the secret.
fn keyring_error(err: keyring_core::Error) -> SecretError {
    match err {
        keyring_core::Error::NoStorageAccess(_) | keyring_core::Error::PlatformFailure(_) => {
            SecretError::Unavailable
        }
        _ => SecretError::Io("keyring operation failed".into()),
    }
}

impl SecretStore for SystemSecretStore {
    fn kind(&self) -> SecretBackend {
        SecretBackend::System
    }

    fn put(&self, id: PlaylistId, url: &SecretUrl) -> Result<(), SecretError> {
        self.entry(id)?
            .set_password(url.expose())
            .map_err(keyring_error)
    }

    fn get(&self, id: PlaylistId) -> Result<Option<SecretUrl>, SecretError> {
        match self.entry(id)?.get_password() {
            Ok(url) => Ok(Some(SecretUrl::new(url))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(err) => Err(keyring_error(err)),
        }
    }

    fn delete(&self, id: PlaylistId) -> Result<(), SecretError> {
        match self.entry(id)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(err) => Err(keyring_error(err)),
        }
    }
}

/// What [`migrate_file_to_system`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MigrationReport {
    /// Secrets that are in the system store, read back and equal to the ones in the file.
    pub migrated: usize,
    /// Secrets (or the removal of the file) that did not work; the file stays.
    pub failed: usize,
}

/// Moves the secrets of `secrets.json` into the system store: each one is written, read back and
/// compared, and the file is deleted only when all of them match, so an interruption at any point
/// loses nothing and the next start finishes the job. A file that cannot be read is left alone.
pub fn migrate_file_to_system(file: &OwnerOnlyFile, system: &SystemSecretStore) -> MigrationReport {
    let _guard = file.lock.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(entries) = file.read_strict() else {
        return MigrationReport::default();
    };
    let mut report = MigrationReport::default();
    for (key, url) in &entries {
        let moved = system.entry_for(&entry_name(key)).is_ok_and(|entry| {
            entry.set_password(url).is_ok() && entry.get_password().is_ok_and(|read| read == *url)
        });
        if moved {
            report.migrated += 1;
        } else {
            report.failed += 1;
        }
    }
    if report.failed == 0 && fs::remove_file(&file.path).is_err() {
        report.failed += 1;
    }
    report
}

/// The system store while `secrets.json` still holds secrets that could not be moved: reads fall
/// back to the file, and anything written or deleted goes to the system and leaves the file.
#[derive(Debug)]
struct Migrating {
    system: SystemSecretStore,
    file: OwnerOnlyFile,
}

impl Migrating {
    /// The file is of no use once it is empty.
    fn forget(&self, id: PlaylistId) {
        if self.file.delete(id).is_err() {
            log::warn!("could not remove a migrated secret from the file");
        }
        self.file.remove_if_empty();
    }
}

impl SecretStore for Migrating {
    fn kind(&self) -> SecretBackend {
        SecretBackend::System
    }

    fn put(&self, id: PlaylistId, url: &SecretUrl) -> Result<(), SecretError> {
        self.system.put(id, url)?;
        self.forget(id);
        Ok(())
    }

    fn get(&self, id: PlaylistId) -> Result<Option<SecretUrl>, SecretError> {
        match self.system.get(id)? {
            Some(url) => Ok(Some(url)),
            None => self.file.get(id),
        }
    }

    fn delete(&self, id: PlaylistId) -> Result<(), SecretError> {
        self.system.delete(id)?;
        self.forget(id);
        Ok(())
    }
}

/// `secrets.json` with mode 0600: `{"<playlist id>": "<url>"}`. Only used when the system has
/// no keyring; the user is warned once (Settings.insecure_secret_warning_shown).
#[derive(Debug)]
pub struct OwnerOnlyFile {
    path: PathBuf,
    lock: Mutex<()>,
}

impl OwnerOnlyFile {
    pub fn open(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join(SECRETS_FILE),
            lock: Mutex::new(()),
        }
    }

    /// A missing or unreadable file counts as empty: secrets are then asked for again.
    fn read(&self) -> BTreeMap<String, String> {
        fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// The entries of a file that exists and parses; `None` for a missing or unreadable one.
    fn read_strict(&self) -> Option<BTreeMap<String, String>> {
        serde_json::from_slice(&fs::read(&self.path).ok()?).ok()
    }

    fn remove_if_empty(&self) {
        if self.read_strict().is_some_and(|map| map.is_empty()) {
            let _ = fs::remove_file(&self.path);
        }
    }

    fn write(&self, map: &BTreeMap<String, String>) -> Result<(), SecretError> {
        let io = |e: std::io::Error| SecretError::Io(e.kind().to_string());
        let bytes = serde_json::to_vec_pretty(map).map_err(|e| SecretError::Io(e.to_string()))?;
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(io)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&tmp).map_err(io)?;
        file.write_all(&bytes).map_err(io)?;
        file.sync_all().map_err(io)?;
        drop(file);
        fs::rename(&tmp, &self.path).map_err(io)
    }
}

impl SecretStore for OwnerOnlyFile {
    fn kind(&self) -> SecretBackend {
        SecretBackend::OwnerOnlyFile
    }

    fn put(&self, id: PlaylistId, url: &SecretUrl) -> Result<(), SecretError> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut map = self.read();
        map.insert(id.0.to_string(), url.expose().to_owned());
        self.write(&map)
    }

    fn get(&self, id: PlaylistId) -> Result<Option<SecretUrl>, SecretError> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(self.read().remove(&id.0.to_string()).map(SecretUrl::new))
    }

    fn delete(&self, id: PlaylistId) -> Result<(), SecretError> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut map = self.read();
        if map.remove(&id.0.to_string()).is_some() {
            self.write(&map)?;
        }
        Ok(())
    }
}
