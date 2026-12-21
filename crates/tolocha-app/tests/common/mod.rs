//! Shared helpers for the application scenarios.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use tolocha_core::library::Library;
use tolocha_core::model::Timestamp;
use tolocha_core::testing::{FakeClock, FakeFetcher};
use tolocha_store::store::SqliteStore;

static COUNTER: AtomicU32 = AtomicU32::new(0);

pub fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tolocha-app-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// One run of the application over `dir`, without a window: the same services `main` builds,
/// with a scripted network and clock.
pub struct Run {
    pub store: Arc<SqliteStore>,
    pub library: Library,
    pub fetcher: Arc<FakeFetcher>,
    pub clock: Arc<FakeClock>,
}

impl Run {
    pub fn open(dir: &Path, now: i64) -> Self {
        let store = Arc::new(SqliteStore::open(dir, Some("es-ES")).unwrap());
        let secrets = tolocha_store::secrets::open_secret_store(dir, None);
        let fetcher = Arc::new(FakeFetcher::new());
        let clock = Arc::new(FakeClock::new(Timestamp::from_millis(now)));
        let library = Library::new(store.clone(), secrets, fetcher.clone(), clock.clone());
        Self {
            store,
            library,
            fetcher,
            clock,
        }
    }
}

pub const PLAYLIST: &str = "#EXTM3U
#EXTINF:-1 tvg-id=\"one\" tvg-logo=\"http://logos.example/one.png\" group-title=\"News\",Canal Uno
http://streams.example/one.ts
#EXTINF:-1 group-title=\"Sport\",Canal Dos
http://streams.example/two.ts
";
