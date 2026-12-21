//! Platform integration: directories, system locale, keyring store and file picker.

use std::path::PathBuf;
use std::sync::Arc;

use keyring_core::CredentialStore;

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod file_picker_desktop;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
use linux as imp;
#[cfg(target_os = "windows")]
use windows as imp;

/// Where the app keeps its data (database, snapshots, secrets file) and its cache (logs, logos).
#[derive(Debug, Clone)]
pub struct Dirs {
    pub data: PathBuf,
    pub cache: PathBuf,
}

impl Dirs {
    /// The platform directories, or `<root>/data` and `<root>/cache` with `--data-dir <root>`.
    pub fn resolve(root: Option<PathBuf>) -> Self {
        match root {
            Some(root) => Self {
                data: root.join("data"),
                cache: root.join("cache"),
            },
            None => imp::dirs(),
        }
    }
}

/// The system keyring, or `None` when the platform has none.
pub fn keyring_store() -> Option<Arc<CredentialStore>> {
    imp::keyring_store()
}

/// Language code of the user interface (`es`, `en`…), as the system reports it.
#[derive(Debug, Clone, Copy, Default)]
pub struct DesktopLocale;

impl tolocha_core::ports::SystemLocale for DesktopLocale {
    fn locale(&self) -> Option<String> {
        sys_locale::get_locale()
    }
}

/// Whether the app runs on a television (only Android TV reports one).
pub fn is_television() -> bool {
    false
}
