//! Windows: `%APPDATA%`/`%LOCALAPPDATA%` and the Windows Credential Manager (research.md R-10).

use std::path::PathBuf;
use std::sync::Arc;

use keyring_core::CredentialStore;
use tolocha_ui::controllers::player::SystemMemory;

use super::Dirs;
use super::system::ProcessorTimes;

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

/// `FILETIME`: 100 ns units in two halves.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct FileTime {
    low: u32,
    high: u32,
}

impl FileTime {
    fn value(self) -> u64 {
        u64::from(self.high) << 32 | u64::from(self.low)
    }
}

/// `MEMORYSTATUSEX`.
#[repr(C)]
#[derive(Default)]
struct MemoryStatus {
    length: u32,
    load: u32,
    total_physical: u64,
    available_physical: u64,
    others: [u64; 5],
}

#[allow(unsafe_code)]
// SAFETY: the declarations match those of processthreadsapi.h and sysinfoapi.h; `BOOL` is an i32.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
}

pub fn processor_times() -> Option<ProcessorTimes> {
    let (mut idle, mut kernel, mut user) = Default::default();
    #[allow(unsafe_code)]
    // SAFETY: the three pointers are to live, writable `FileTime`s with the layout of `FILETIME`.
    let read = unsafe { GetSystemTimes(&raw mut idle, &raw mut kernel, &raw mut user) };
    // The kernel time includes the idle one.
    (read != 0).then(|| ProcessorTimes {
        idle: idle.value(),
        total: kernel.value() + user.value(),
    })
}

pub fn system_memory() -> Option<SystemMemory> {
    let mut status = MemoryStatus {
        length: u32::try_from(size_of::<MemoryStatus>()).ok()?,
        ..MemoryStatus::default()
    };
    #[allow(unsafe_code)]
    // SAFETY: the pointer is to a live, writable struct with the layout of `MEMORYSTATUSEX`, and
    // `length` holds its size as the function requires.
    let read = unsafe { GlobalMemoryStatusEx(&raw mut status) };
    (read != 0).then(|| SystemMemory {
        used: status
            .total_physical
            .saturating_sub(status.available_physical),
        total: status.total_physical,
    })
}
