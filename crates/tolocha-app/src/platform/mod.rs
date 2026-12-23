//! Platform integration: directories, system locale, keyring store and file picker.

use std::path::PathBuf;
use std::sync::Arc;

use keyring_core::CredentialStore;
use tolocha_ui::controllers::player::ScreenMode;

#[cfg(target_os = "android")]
pub(crate) mod android;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod desktop_update;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod file_picker_desktop;
#[cfg(target_os = "linux")]
mod linux;
mod remote_keys;
pub mod system;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "android")]
use android as imp;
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

/// The dialog that chooses a local playlist.
pub fn file_picker() -> Arc<dyn tolocha_ui::file_picker::FilePicker> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    return Arc::new(file_picker_desktop::DesktopFilePicker);
    #[cfg(target_os = "android")]
    return Arc::new(android::AndroidFilePicker);
}

/// What can be done with a new version.
pub fn update_installer() -> Arc<dyn tolocha_core::ports::UpdateInstaller> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    return Arc::new(desktop_update::DesktopInstaller);
    #[cfg(target_os = "android")]
    return Arc::new(android::AndroidInstaller);
}

/// Opens addresses in the browser of the system.
pub fn links() -> Arc<dyn tolocha_core::ports::Links> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    return Arc::new(desktop_update::Browser);
    #[cfg(target_os = "android")]
    return Arc::new(android::AndroidLinks);
}

/// Android drops announcements of other devices unless asked not to; elsewhere there is
/// nothing to do.
pub(crate) fn set_multicast(on: bool) {
    #[cfg(target_os = "android")]
    android::set_multicast(on);
    #[cfg(not(target_os = "android"))]
    let _ = on;
}

/// The refresh rate of the display in Hz, where the platform can tell it (Android). Elsewhere
/// `--display-fps` gives it.
pub fn display_refresh_rate() -> Option<f64> {
    #[cfg(target_os = "android")]
    return android::display_refresh_rate();
    #[cfg(not(target_os = "android"))]
    return None;
}

/// The mode of the display where the platform tells it from any thread (Android). On a desktop
/// the window knows its own: see [`window_screen`].
fn screen_mode() -> Option<ScreenMode> {
    #[cfg(target_os = "android")]
    return android::screen_mode();
    #[cfg(not(target_os = "android"))]
    return None;
}

/// The mode of the display that shows this window. Only from the UI thread.
pub fn window_screen(window: &slint::Window) -> Option<ScreenMode> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        use slint::winit_030::WinitWindowAccessor;
        let monitor = window.with_winit_window(|w| w.current_monitor())??;
        let size = monitor.size();
        Some(ScreenMode {
            width: size.width,
            height: size.height,
            refresh_millihertz: monitor.refresh_rate_millihertz(),
        })
    }
    #[cfg(target_os = "android")]
    {
        let _ = window;
        None
    }
}

/// Keeps the screen on and the screen saver away while a channel plays (research.md R-41).
/// Used only from the UI thread. The system lets go by itself when the app ends.
#[derive(Debug, Default)]
pub struct ScreenAwake {
    on: bool,
    platform: imp::Awake,
}

impl ScreenAwake {
    pub fn set(&mut self, on: bool) {
        if self.on != on {
            self.on = on;
            self.platform.set(on);
        }
    }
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
