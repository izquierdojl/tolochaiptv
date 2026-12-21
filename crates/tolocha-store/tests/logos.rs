//! `FsLogoCache` (FR-013; data-model.md LogoCacheEntry).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use tolocha_core::model::Timestamp;
use tolocha_core::ports::{LogoCache, LogoLookup};
use tolocha_core::testing::FakeClock;
use tolocha_store::logos::{FsLogoCache, MAX_LOGO_BYTES};
use tolocha_store::store::SqliteStore;

const URL: &str = "http://logos.example/a.png?token=s3cret";

fn png(len: usize) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.resize(len, 7);
    bytes
}

fn cache(limit: u64) -> (FsLogoCache, Arc<FakeClock>, std::path::PathBuf) {
    let dir = common::temp_dir();
    let store = SqliteStore::open(&dir, None).unwrap();
    let clock = Arc::new(FakeClock::new(Timestamp::from_millis(1_000)));
    let cache = store.logo_cache(clock.clone(), limit).unwrap();
    (cache, clock, dir)
}

#[test]
fn stored_logo_is_a_hit_with_the_same_bytes() {
    let (cache, _, _) = cache(1 << 20);
    assert_eq!(cache.get(URL), LogoLookup::Miss);
    let path = cache.store(URL, &png(100)).unwrap();
    assert_eq!(path.extension().unwrap(), "png");
    assert_eq!(std::fs::read(&path).unwrap(), png(100));
    assert_eq!(cache.get(URL), LogoLookup::Hit(path));
}

#[test]
fn the_url_is_kept_only_as_a_hash() {
    let (cache, _, dir) = cache(1 << 20);
    let path = cache.store(URL, &png(100)).unwrap();
    assert!(!path.to_string_lossy().contains("s3cret"));
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let data = std::fs::read(&path).unwrap();
            assert!(!data.windows(6).any(|w| w == b"s3cret"), "{path:?}");
        }
    }
}

#[test]
fn a_failure_is_not_retried_for_a_day() {
    let (cache, clock, _) = cache(1 << 20);
    cache.mark_failed(URL);
    clock.advance(Duration::from_secs(23 * 3600));
    assert_eq!(cache.get(URL), LogoLookup::RecentlyFailed);
    clock.advance(Duration::from_secs(2 * 3600));
    assert_eq!(cache.get(URL), LogoLookup::Miss);
}

#[test]
fn too_large_or_not_an_image_is_rejected_and_fails() {
    let (cache, _, _) = cache(1 << 20);
    assert!(cache.store("a", &png(MAX_LOGO_BYTES + 1)).is_err());
    assert_eq!(cache.get("a"), LogoLookup::RecentlyFailed);
    assert!(cache.store("b", b"<html>no</html>").is_err());
    assert_eq!(cache.get("b"), LogoLookup::RecentlyFailed);
    assert!(cache.store("c", &png(MAX_LOGO_BYTES)).is_ok());
}

#[test]
fn the_least_recently_used_logo_is_evicted() {
    let (cache, clock, _) = cache(250);
    let a = cache.store("a", &png(100)).unwrap();
    clock.advance(Duration::from_secs(1));
    let b = cache.store("b", &png(100)).unwrap();
    clock.advance(Duration::from_secs(1));
    assert!(matches!(cache.get("a"), LogoLookup::Hit(_)));
    clock.advance(Duration::from_secs(1));
    cache.store("c", &png(100)).unwrap();
    assert_eq!(cache.get("b"), LogoLookup::Miss);
    assert!(!b.exists());
    assert!(a.exists());
    assert!(matches!(cache.get("c"), LogoLookup::Hit(_)));
}
