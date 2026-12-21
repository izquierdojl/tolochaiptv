//! Windows: `%APPDATA%`/`%LOCALAPPDATA%` and the Windows Credential Manager (research.md R-10).

use std::path::PathBuf;
use std::sync::Arc;

use keyring_core::CredentialStore;

use super::Dirs;

const APP_DIR: &str = "TolochaIPTV";

fn known(var: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(APP_DIR)
}

pub fn dirs() -> Dirs {
    Dirs {
        data: known("APPDATA"),
        cache: known("LOCALAPPDATA").join("cache"),
    }
}

pub fn keyring_store() -> Option<Arc<CredentialStore>> {
    match windows_native_keyring_store::Store::new() {
        Ok(store) => Some(store),
        Err(err) => {
            log::warn!("system keyring unavailable: {err}");
            None
        }
    }
}
