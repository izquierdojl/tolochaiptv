//! Android. The app keeps everything in its private storage. The system keystore and the file
//! picker (T055) are not connected yet.

use std::sync::Arc;

use keyring_core::CredentialStore;
use tolocha_ui::file_picker::{FilePicker, PickedFile};

use super::Dirs;

/// Only used without `internal_data_path`, which `android_main` passes as the root.
pub fn dirs() -> Dirs {
    Dirs {
        data: std::env::temp_dir().join("data"),
        cache: std::env::temp_dir().join("cache"),
    }
}

/// Without it, credentials go to a file in the private storage of the app.
pub fn keyring_store() -> Option<Arc<CredentialStore>> {
    None
}

#[derive(Debug, Clone, Copy, Default)]
pub struct NoFilePicker;

impl FilePicker for NoFilePicker {
    fn pick_playlist(&self) -> Option<PickedFile> {
        log::warn!("choosing a file is not available on Android yet");
        None
    }
}
