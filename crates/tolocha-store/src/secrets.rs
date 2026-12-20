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
pub fn open_secret_store(
    data_dir: &Path,
    system: Option<Arc<CredentialStore>>,
) -> Arc<dyn SecretStore> {
    if let Some(store) = system {
        keyring_core::set_default_store(store);
        if probe() {
            return Arc::new(SystemSecretStore);
        }
    }
    Arc::new(OwnerOnlyFile::open(data_dir))
}

fn probe() -> bool {
    let Ok(entry) = Entry::new(SERVICE, "probe") else {
        return false;
    };
    let ok =
        entry.set_password("probe").is_ok() && entry.get_password().is_ok_and(|p| p == "probe");
    let _ = entry.delete_credential();
    ok
}

/// The default `keyring-core` store, set by [`open_secret_store`].
#[derive(Debug, Clone, Copy)]
pub struct SystemSecretStore;

fn entry(id: PlaylistId) -> Result<Entry, SecretError> {
    Entry::new(SERVICE, &format!("playlist-{}", id.0)).map_err(keyring_error)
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
        entry(id)?.set_password(url.expose()).map_err(keyring_error)
    }

    fn get(&self, id: PlaylistId) -> Result<Option<SecretUrl>, SecretError> {
        match entry(id)?.get_password() {
            Ok(url) => Ok(Some(SecretUrl::new(url))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(err) => Err(keyring_error(err)),
        }
    }

    fn delete(&self, id: PlaylistId) -> Result<(), SecretError> {
        match entry(id)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(err) => Err(keyring_error(err)),
        }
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
