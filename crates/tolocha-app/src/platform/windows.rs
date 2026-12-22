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

/// The display lock of the thread that asks for it, which is always the one of the UI.
#[derive(Debug, Default)]
pub struct Awake;

impl Awake {
    #[allow(clippy::unused_self)]
    pub fn set(&mut self, on: bool) {
        const ES_CONTINUOUS: u32 = 0x8000_0000;
        const ES_SYSTEM_REQUIRED: u32 = 0x1;
        const ES_DISPLAY_REQUIRED: u32 = 0x2;

        #[allow(unsafe_code)]
        // SAFETY: the declaration matches `EXECUTION_STATE SetThreadExecutionState(EXECUTION_STATE)`
        // of winbase.h, where `EXECUTION_STATE` is a DWORD.
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetThreadExecutionState(flags: u32) -> u32;
        }

        let flags = if on {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        #[allow(unsafe_code)]
        // SAFETY: it takes flags by value, has no other precondition and works on any thread.
        let previous = unsafe { SetThreadExecutionState(flags) };
        if previous == 0 {
            log::warn!("the display lock could not be changed");
        }
    }
}
