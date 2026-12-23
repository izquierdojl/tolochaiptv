//! Specification 005: opening a backup must never panic, whatever the file holds.
#![no_main]

use std::sync::{Arc, OnceLock};

use libfuzzer_sys::fuzz_target;
use tolocha_core::ports::SecretBackend;
use tolocha_core::testing::MemSecretStore;
use tolocha_store::backup::{Backups, check_header};
use tolocha_store::changes::SqliteChanges;
use tolocha_store::store::SqliteStore;

fn backups() -> Option<&'static Backups> {
    static BACKUPS: OnceLock<Option<Backups>> = OnceLock::new();
    BACKUPS
        .get_or_init(|| {
            let dir = std::env::temp_dir().join(format!("tolocha-fuzz-{}", std::process::id()));
            std::fs::create_dir_all(&dir).ok()?;
            let store = SqliteStore::open(&dir, None).ok()?;
            let secrets = Arc::new(MemSecretStore::new(SecretBackend::System));
            let changes = SqliteChanges::new(store.clone(), secrets);
            Some(Backups::new(store, changes))
        })
        .as_ref()
}

fuzz_target!(|data: &[u8]| {
    let mut header = data;
    if check_header(&mut header).is_err() {
        return;
    }
    // Slow past here (key derivation): only what has a good header gets this far.
    if let Some(backups) = backups() {
        let mut input = data;
        let _ = backups.open(&mut input, "password");
    }
});
