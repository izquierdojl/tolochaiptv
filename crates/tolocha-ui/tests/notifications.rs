#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use tolocha_core::model::LoadOutcome;
use tolocha_ui::controllers::notifications::{Notice, Notifications, TOAST_DURATION, after_load};

#[test]
fn skipped_entries_and_insecure_storage_are_reported() {
    let ok = LoadOutcome::Ok {
        channels: 10,
        skipped: 3,
        duplicates: 0,
    };
    assert_eq!(
        after_load(&ok, true),
        [Notice::SkippedEntries(3), Notice::InsecureSecretStorage]
    );
    let clean = LoadOutcome::Ok {
        channels: 10,
        skipped: 0,
        duplicates: 2,
    };
    assert!(after_load(&clean, false).is_empty());
}

#[test]
fn toasts_expire_and_dialogs_wait() {
    let t0 = Instant::now();
    let mut n = Notifications::default();
    n.extend(
        [Notice::SkippedEntries(1), Notice::InsecureSecretStorage],
        t0,
    );
    assert_eq!(n.current(), Some(Notice::SkippedEntries(1)));
    assert_eq!(n.deadline(), Some(t0 + TOAST_DURATION));
    assert_eq!(
        n.poll(t0 + Duration::from_secs(1)),
        Some(Notice::SkippedEntries(1))
    );
    let later = t0 + TOAST_DURATION;
    assert_eq!(n.poll(later), Some(Notice::InsecureSecretStorage));
    assert_eq!(n.deadline(), None);
    assert_eq!(
        n.poll(later + Duration::from_secs(60)),
        Some(Notice::InsecureSecretStorage)
    );
    assert_eq!(n.dismiss(later), None);
}
