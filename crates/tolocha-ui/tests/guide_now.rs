//! Specification 005, US1: what the rows and the panel show of the guide, the guide of a
//! playlist in its form, the one offer and the notices of the playlist manager.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::guide::matching::MatchKind;
use tolocha_core::guide::schedule::{NowNext, Slot};
use tolocha_core::guide::{GuideError, GuideOutcome, GuideSummary};
use tolocha_core::library::GuideChoice;
use tolocha_core::model::{GuideMode, PlaylistId, PlaylistName, RefreshPolicy, Timestamp};
use tolocha_core::ports::{GuideInfo, StoredPlaylist, StoredSource, StoredUrl};
use tolocha_core::redact::{RedactedUrl, SecretUrl};
use tolocha_ui::controllers::playlist_form::{Field, FormError, GuideKind, PlaylistForm};
use tolocha_ui::controllers::playlists::{GuideStatus, guide_status};
use tolocha_ui::guide_view::{self, GuideData, clock};
use tolocha_ui::input::{Action, Direction};

fn slot(title: &str, start: i64, stop: i64) -> Option<Slot> {
    Some(Slot {
        title: title.into(),
        start,
        stop,
    })
}

fn data() -> GuideData {
    GuideData::new(
        [
            (MatchKind::Id, "uno.es".to_owned(), 0),
            (MatchKind::Name, "dos".to_owned(), 1),
        ],
        [(
            0,
            NowNext {
                previous: slot("Antes", 0, 1000),
                current: slot("Ahora", 1000, 2000),
                next: slot("Luego", 2000, 3000),
            },
        )],
    )
}

#[test]
fn a_row_shows_what_is_on_and_how_far_it_is() {
    let guide = data();
    let row = |id, name, at| guide.row(id, name, at);
    assert_eq!(
        row(Some("uno.es"), "La Uno", 1250),
        Some(("Ahora".into(), 25))
    );
    assert_eq!(
        row(Some("uno.es"), "La Uno", 2500),
        Some(("Luego".into(), 50))
    );
    assert_eq!(
        row(Some("uno.es"), "La Uno", 3000),
        None,
        "the guide expired"
    );
    assert_eq!(
        row(None, "Dos HD", 1250),
        None,
        "a channel without programmes"
    );
    assert_eq!(row(Some("otro"), "Tres", 1250), None);
}

#[test]
fn the_panel_shows_current_and_next_also_behind_live() {
    let guide = data();
    let panel = guide.panel(Some("uno.es"), "La Uno", 1500).unwrap();
    assert_eq!(panel.current.as_ref().unwrap().title, "Ahora");
    assert_eq!(panel.percent, 50);
    assert_eq!(panel.next.unwrap().title, "Luego");
    // Watching 10 minutes behind.
    let behind = guide.panel(Some("uno.es"), "La Uno", 1500 - 600).unwrap();
    assert_eq!(behind.current.unwrap().title, "Antes");
    assert_eq!(behind.next.unwrap().title, "Ahora");
    assert_eq!(guide.panel(Some("uno.es"), "La Uno", 9000), None);
    assert_eq!(guide.panel(None, "Nada", 1500), None);
}

#[test]
fn videos_show_no_programme() {
    guide_view::replace(Some(data()), 1250);
    let film = SecretUrl::new("http://h.tv/movie/u/p/1.mkv");
    let live = SecretUrl::new("http://h.tv/live/1.ts");
    assert_eq!(
        guide_view::row(&live, Some("uno.es"), "x"),
        Some(("Ahora".into(), 25))
    );
    assert_eq!(guide_view::row(&film, Some("uno.es"), "x"), None);
    guide_view::replace(None, 1250);
    assert_eq!(guide_view::row(&live, Some("uno.es"), "x"), None);
}

#[test]
fn hours_follow_the_language_and_the_zone() {
    // 1970-01-01 20:05 UTC.
    let at = 20 * 3600 + 5 * 60;
    assert_eq!(clock(at, 3600, "es"), "21:05");
    assert_eq!(clock(at, 0, "en"), "8:05 PM");
    assert_eq!(clock(at, -8 * 3600, "en"), "12:05 PM");
    assert_eq!(clock(at, 4 * 3600, "en"), "12:05 AM");
}

fn filled() -> PlaylistForm {
    let mut form = PlaylistForm::new([]);
    form.set_url("http://h.tv/a.m3u");
    form
}

#[test]
fn a_new_playlist_uses_its_guide_unless_told_otherwise() {
    let mut form = filled();
    assert_eq!(form.guide(), GuideKind::Declared);
    assert_eq!(form.submit().unwrap().guide, GuideChoice::Declared);
}

#[test]
fn the_three_choices_and_their_address() {
    let mut form = filled();
    form.set_guide(GuideKind::Off);
    assert_eq!(form.clone().submit().unwrap().guide, GuideChoice::Off);
    form.set_guide(GuideKind::Custom);
    assert_eq!(
        form.clone().submit().err(),
        Some(FormError::MissingGuideUrl)
    );
    form.set_guide_url("ftp://g.tv/x");
    assert_eq!(
        form.clone().submit().err(),
        Some(FormError::InvalidGuideUrl)
    );
    form.set_guide_url(" http://g.tv/x.xml ");
    assert_eq!(
        form.submit().unwrap().guide,
        GuideChoice::Custom(SecretUrl::new("http://g.tv/x.xml"))
    );
}

#[test]
fn the_guide_fields_are_reached_with_the_arrows() {
    let mut form = filled();
    form.focus(Field::Referrer);
    form.apply(Action::MoveFocus(Direction::Down));
    assert_eq!(form.focused(), Field::Guide);
    // "OK" goes through the three choices, like the arrows left and right.
    form.apply(Action::Activate);
    assert_eq!(form.guide(), GuideKind::Custom);
    form.apply(Action::MoveFocus(Direction::Down));
    assert_eq!(form.focused(), Field::GuideUrl);
    assert!(form.text_focused());
    form.focus(Field::Guide);
    form.apply(Action::MoveFocus(Direction::Right));
    assert_eq!(form.guide(), GuideKind::Off);
    form.apply(Action::MoveFocus(Direction::Down));
    assert_ne!(form.focused(), Field::GuideUrl, "no address to write");
    form.apply(Action::MoveFocus(Direction::Up));
    assert_eq!(form.focused(), Field::Guide);
}

fn row(guide: GuideInfo, refresh: RefreshPolicy) -> StoredPlaylist {
    StoredPlaylist {
        id: PlaylistId(1),
        name: PlaylistName::new("Casa").unwrap(),
        source: StoredSource::Url {
            url: Some(SecretUrl::new("http://h.tv/a.m3u")),
            redacted: RedactedUrl::from_raw("http://h.tv/a.m3u"),
            has_secret: false,
        },
        user_agent: None,
        referrer: None,
        refresh,
        last_success_at: None,
        last_attempt: None,
        last_used_at: Timestamp(0),
        content_hash: None,
        guide,
    }
}

fn address(raw: &str) -> StoredUrl {
    let url = SecretUrl::new(raw);
    StoredUrl {
        redacted: url.redacted(),
        has_secret: url.has_credentials(),
        url: (!url.has_credentials()).then_some(url),
    }
}

#[test]
fn editing_keeps_the_choice_unless_it_is_changed() {
    let guide = GuideInfo {
        mode: GuideMode::Custom,
        custom: Some(address("http://g.tv/x.xml?password=p4ss")),
        ..GuideInfo::default()
    };
    let stored = row(guide, RefreshPolicy::Never);
    let mut form = PlaylistForm::edit(&stored, Vec::new());
    assert_eq!(form.guide(), GuideKind::Custom);
    assert!(!form.guide_url().contains("p4ss"));
    assert_eq!(form.submit_edit().unwrap().guide, None);
    form.set_guide_url("http://g.tv/y.xml");
    assert_eq!(
        form.submit_edit().unwrap().guide,
        Some(GuideChoice::Custom(SecretUrl::new("http://g.tv/y.xml")))
    );
    form.set_guide(GuideKind::Declared);
    assert_eq!(
        form.submit_edit().unwrap().guide,
        Some(GuideChoice::Declared)
    );
    // A playlist that was never asked stays so if the guide is not touched.
    let stored = row(GuideInfo::default(), RefreshPolicy::Never);
    let mut form = PlaylistForm::edit(&stored, Vec::new());
    assert_eq!(form.submit_edit().unwrap().guide, None);
}

#[test]
fn the_offer_is_made_once_and_only_with_a_declared_guide() {
    let mut guide = GuideInfo {
        declared: Some(address("http://g.tv/x.xml")),
        ..GuideInfo::default()
    };
    assert!(guide.should_offer());
    for answered in [GuideMode::Auto, GuideMode::Off] {
        guide.mode = answered;
        assert!(!guide.should_offer());
    }
    assert!(!GuideInfo::default().should_offer());
}

#[test]
fn what_the_manager_says_about_the_guide() {
    let status = |guide, refresh| guide_status(&row(guide, refresh), false);
    let on = |outcome| GuideInfo {
        mode: GuideMode::Auto,
        declared: Some(address("http://g.tv/x.xml")),
        outcome,
        ..GuideInfo::default()
    };
    assert_eq!(status(on(None), RefreshPolicy::Daily), GuideStatus::Pending);
    let failed = GuideOutcome::Failed(GuideError::NoMatch);
    assert_eq!(
        status(on(Some(failed)), RefreshPolicy::Daily),
        GuideStatus::Failed(GuideError::NoMatch)
    );
    let loaded = GuideOutcome::Ok(GuideSummary::default());
    assert_eq!(
        status(on(Some(loaded)), RefreshPolicy::Daily),
        GuideStatus::Ok
    );
    assert_eq!(
        guide_status(&row(on(None), RefreshPolicy::Daily), true),
        GuideStatus::Loading
    );
    // Saved before the guide existed and never updated: only "Update now" finds it.
    assert_eq!(
        status(GuideInfo::default(), RefreshPolicy::Never),
        GuideStatus::UpdateToFind
    );
    assert_eq!(
        status(GuideInfo::default(), RefreshPolicy::Daily),
        GuideStatus::None
    );
    let off = GuideInfo {
        mode: GuideMode::Off,
        ..GuideInfo::default()
    };
    assert_eq!(status(off, RefreshPolicy::Never), GuideStatus::None);
}

#[test]
fn settings_turns_the_guide_of_the_playlist_on_and_off() {
    use tolocha_core::model::{Language, StartupChannel};
    use tolocha_ui::controllers::settings::{SettingsEffect, SettingsItem, SettingsView};

    let plain = SettingsView::new(Language::Es, StartupChannel::None, Vec::new());
    let mut without = plain.clone();
    let down = Action::MoveFocus(Direction::Down);
    for _ in 0..3 {
        without.apply(down);
    }
    assert_eq!(
        without.focused(),
        SettingsItem::Sharing,
        "no playlist, no row"
    );

    let mut view = plain.with_guide(Some(false));
    for _ in 0..3 {
        view.apply(down);
    }
    assert_eq!(view.focused(), SettingsItem::Guide);
    assert_eq!(view.apply(Action::Activate), SettingsEffect::Guide(true));
    assert_eq!(view.guide(), Some(true));
    assert_eq!(view.set_guide(true), SettingsEffect::Changed);
    assert_eq!(view.set_guide(false), SettingsEffect::Guide(false));
    view.apply(down);
    assert_eq!(view.focused(), SettingsItem::Sharing);
    view.apply(down);
    assert_eq!(view.focused(), SettingsItem::Backup);
}
