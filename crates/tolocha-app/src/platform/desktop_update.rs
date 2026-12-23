//! Linux and Windows: a new version is only announced, with the address of its page
//! (specification 005, FR-040; research.md R-56).

use std::path::Path;

use tolocha_core::ports::{InstallOutcome, InstallSupport, Links, UpdateInstaller};
use tolocha_core::release::Apk;

#[derive(Debug, Clone, Copy, Default)]
pub struct DesktopInstaller;

impl UpdateInstaller for DesktopInstaller {
    fn support(&self) -> InstallSupport {
        InstallSupport::Link
    }
    fn can_install(&self) -> bool {
        false
    }
    fn open_permission(&self) {}
    fn free_space(&self, _: &Path) -> Option<u64> {
        None
    }
    fn install(&self, _: &Path, _: &Apk) -> InstallOutcome {
        InstallOutcome::Rejected
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Browser;

impl Links for Browser {
    fn open(&self, url: &str) -> bool {
        match webbrowser::open(url) {
            Ok(()) => true,
            Err(err) => {
                log::warn!("no browser took the address: {err}");
                false
            }
        }
    }
}
