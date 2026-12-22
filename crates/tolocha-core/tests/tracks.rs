//! Recognising the chosen track again (specification 003; data-model.md "Elección de pistas").
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::tracks::{Track, TrackChoice, TrackKind, TrackRef, find};

fn track(id: i64, kind: TrackKind, language: Option<&str>, title: Option<&str>) -> Track {
    Track {
        id,
        kind,
        ordinal: u32::try_from(id).unwrap(),
        language: language.map(str::to_owned),
        title: title.map(str::to_owned),
        selected: false,
    }
}

fn audio(id: i64, language: Option<&str>, title: Option<&str>) -> Track {
    track(id, TrackKind::Audio, language, title)
}

fn wanted(language: Option<&str>, title: Option<&str>, ordinal: u32) -> TrackRef {
    TrackRef {
        language: language.map(str::to_owned),
        title: title.map(str::to_owned),
        ordinal,
    }
}

fn found(tracks: &[Track], wanted: &TrackRef) -> Option<i64> {
    find(tracks, TrackKind::Audio, wanted).map(|t| t.id)
}

#[test]
fn nothing_was_chosen_at_first() {
    let choice = TrackChoice::default();
    assert_eq!((choice.audio, choice.subtitles), (None, None));
}

#[test]
fn language_and_title_come_first() {
    let tracks = [
        audio(1, Some("spa"), None),
        audio(2, Some("spa"), Some("Audiodescripción")),
    ];
    let w = wanted(Some("spa"), Some("Audiodescripción"), 1);
    assert_eq!(found(&tracks, &w), Some(2));
    assert_eq!(tracks[1].reference().ordinal, 2);
}

#[test]
fn a_language_that_only_one_track_has_is_enough() {
    let tracks = [
        audio(1, Some("eng"), Some("new name")),
        audio(2, Some("spa"), None),
    ];
    assert_eq!(
        found(&tracks, &wanted(Some("eng"), Some("old"), 2)),
        Some(1)
    );
    let two = [
        audio(1, Some("eng"), Some("a")),
        audio(2, Some("eng"), Some("b")),
    ];
    assert_eq!(found(&two, &wanted(Some("eng"), Some("c"), 2)), None);
}

#[test]
fn the_position_counts_only_without_language_and_title() {
    let tracks = [audio(1, None, None), audio(2, None, None)];
    assert_eq!(found(&tracks, &wanted(None, None, 2)), Some(2));
    assert_eq!(found(&tracks, &wanted(None, None, 3)), None);
    assert_eq!(found(&tracks, &wanted(Some("spa"), None, 2)), None);
}

#[test]
fn only_tracks_of_the_same_kind_count() {
    let tracks = [track(1, TrackKind::Subtitle, Some("spa"), None)];
    assert_eq!(found(&tracks, &wanted(Some("spa"), None, 1)), None);
}
