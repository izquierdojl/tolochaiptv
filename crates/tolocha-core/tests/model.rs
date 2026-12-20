//! T018 — PlaylistName validation (data-model.md Playlist.name) and redacted sources.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use tolocha_core::model::{PlaylistName, PlaylistNameError, PlaylistSource};
use tolocha_core::redact::SecretUrl;

#[test]
fn name_is_trimmed() {
    assert_eq!(
        PlaylistName::new("  Mi lista  ").unwrap().as_str(),
        "Mi lista"
    );
}

#[test]
fn empty_or_blank_name_is_rejected() {
    assert_eq!(PlaylistName::new(""), Err(PlaylistNameError::Empty));
    assert_eq!(PlaylistName::new("   \t "), Err(PlaylistNameError::Empty));
}

#[test]
fn name_length_is_counted_in_characters_up_to_80() {
    assert!(PlaylistName::new("ñ".repeat(80)).is_ok());
    assert_eq!(
        PlaylistName::new("ñ".repeat(81)),
        Err(PlaylistNameError::TooLong)
    );
}

#[test]
fn case_insensitive_key_for_uniqueness() {
    let a = PlaylistName::new("Fútbol").unwrap();
    let b = PlaylistName::new("FÚTBOL").unwrap();
    assert_eq!(a.uniqueness_key(), b.uniqueness_key());
}

#[test]
fn url_source_display_and_debug_are_redacted() {
    let source = PlaylistSource::from_url(SecretUrl::new("http://juan:s3cr3t@host.tv/list.m3u"));
    assert!(source.has_secret());
    for shown in [source.to_string(), format!("{source:?}")] {
        assert!(
            !shown.contains("juan") && !shown.contains("s3cr3t"),
            "{shown}"
        );
    }
}

#[test]
fn file_sources_show_their_file_name() {
    let file = PlaylistSource::File {
        path: PathBuf::from("/home/u/listas/tv.m3u"),
    };
    assert!(file.to_string().ends_with("tv.m3u"));
    let imported = PlaylistSource::ImportedFile {
        original_name: "canales.m3u8".into(),
        stored: PathBuf::from("/data/imports/1.m3u"),
    };
    assert_eq!(imported.to_string(), "canales.m3u8");
    assert!(!file.has_secret() && !imported.has_secret());
}
