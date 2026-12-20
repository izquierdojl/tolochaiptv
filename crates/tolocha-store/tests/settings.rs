//! T027 — settings defaults and persistence (data-model.md Settings).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::model::{Language, PlaylistId, Settings, StartupChannel};
use tolocha_core::ports::Store;
use tolocha_store::store::SqliteStore;

mod common;

#[test]
fn defaults_follow_the_system_locale() {
    let es = SqliteStore::open(&common::temp_dir(), Some("es_ES.UTF-8")).unwrap();
    assert_eq!(es.settings().unwrap(), Settings::defaults(Some("es")));
    assert_eq!(es.settings().unwrap().language, Language::Es);
    let fr = SqliteStore::open(&common::temp_dir(), Some("fr-FR")).unwrap();
    assert_eq!(fr.settings().unwrap().language, Language::En);
    let none = SqliteStore::open(&common::temp_dir(), None).unwrap();
    assert_eq!(none.settings().unwrap().language, Language::En);
    assert_eq!(
        none.settings().unwrap().startup_channel,
        StartupChannel::None
    );
}

#[test]
fn settings_round_trip_and_survive_reopen() {
    let dir = common::temp_dir();
    let saved = Settings {
        language: Language::En,
        startup_channel: StartupChannel::LastWatched,
        active_playlist: Some(PlaylistId(7)),
        insecure_secret_warning_shown: true,
    };
    SqliteStore::open(&dir, Some("es"))
        .unwrap()
        .save_settings(&saved)
        .unwrap();
    // A different system locale must not override saved settings.
    assert_eq!(
        SqliteStore::open(&dir, Some("en"))
            .unwrap()
            .settings()
            .unwrap(),
        saved
    );
}
