//! Linux: XDG directories and the D-Bus Secret Service keyring (research.md R-10).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use dbus::arg::{PropMap, Variant};
use dbus::blocking::Connection;
use keyring_core::CredentialStore;

use super::Dirs;
pub use super::system::proc::{processor_times, system_memory};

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

/// The screen saver lock. D-Bus calls wait for an answer, so a thread makes them.
#[derive(Debug, Default)]
pub struct Awake {
    requests: Option<Sender<bool>>,
}

impl Awake {
    pub fn set(&mut self, on: bool) {
        let requests = self.requests.get_or_insert_with(|| {
            let (sender, receiver) = channel();
            let spawned = std::thread::Builder::new()
                .name("screen-awake".into())
                .spawn(move || hold_screen(&receiver));
            if let Err(err) = spawned {
                log::warn!("could not start the screen saver thread: {err}");
            }
            sender
        });
        // Without the thread there is nobody to tell.
        let _ = requests.send(on);
    }
}

fn hold_screen(requests: &Receiver<bool>) {
    // The lock lasts as long as the connection that asked for it.
    let mut held: Option<Connection> = None;
    while let Ok(on) = requests.recv() {
        if !on {
            held = None;
        } else if held.is_none() {
            match inhibit() {
                Ok(connection) => held = Some(connection),
                Err(err) => log::warn!("the screen saver cannot be held off: {err}"),
            }
        }
        log::debug!("screen saver held off: {}", held.is_some());
    }
}

/// Asks the desktop or, where it does not answer (inside Flatpak), the portal.
fn inhibit() -> Result<Connection, dbus::Error> {
    const TIMEOUT: Duration = Duration::from_secs(3);
    const REASON: &str = "Playing a channel";
    /// "The session becomes idle", in the flags of the portal.
    const IDLE: u32 = 8;

    let connection = Connection::new_session()?;
    let desktop: Result<(u32,), _> = connection
        .with_proxy(
            "org.freedesktop.ScreenSaver",
            "/org/freedesktop/ScreenSaver",
            TIMEOUT,
        )
        .method_call(
            "org.freedesktop.ScreenSaver",
            "Inhibit",
            ("TolochaIPTV", REASON),
        );
    if let Err(err) = desktop {
        log::debug!("no screen saver service: {err}");
        let mut options = PropMap::new();
        options.insert("reason".into(), Variant(Box::new(REASON.to_owned())));
        let _: (dbus::Path<'static>,) = connection
            .with_proxy(
                "org.freedesktop.portal.Desktop",
                "/org/freedesktop/portal/desktop",
                TIMEOUT,
            )
            .method_call(
                "org.freedesktop.portal.Inhibit",
                "Inhibit",
                ("", IDLE, options),
            )?;
    }
    Ok(connection)
}
