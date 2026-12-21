//! Linux: XDG directories and the D-Bus Secret Service keyring (research.md R-10).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use keyring_core::CredentialStore;

use super::Dirs;

const APP_DIR: &str = "tolochaiptv";

fn xdg(var: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(dir) if PathBuf::from(&dir).is_absolute() => PathBuf::from(dir),
        _ => std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join(fallback),
    }
}

pub fn dirs() -> Dirs {
    Dirs {
        data: xdg("XDG_DATA_HOME", ".local/share").join(APP_DIR),
        cache: xdg("XDG_CACHE_HOME", ".cache").join(APP_DIR),
    }
}

pub fn keyring_store() -> Option<Arc<CredentialStore>> {
    // A bus that accepts connections but never answers must not hang the start-up.
    let config = HashMap::from([("connect-timeout", "3")]);
    match dbus_secret_service_keyring_store::Store::new_with_configuration(&config) {
        Ok(store) => Some(store),
        Err(err) => {
            log::warn!("system keyring unavailable: {err}");
            None
        }
    }
}
