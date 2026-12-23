#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::model::{
    Language, PlaylistId, PlaylistName, RefreshPolicy, StartupChannel, Timestamp,
};
use tolocha_core::ports::{StoredPlaylist, StoredSource};
use tolocha_core::redact::{RedactedUrl, SecretUrl};
use tolocha_ui::controllers::browse::Entry;
use tolocha_ui::controllers::playlist_form::{FormError, PlaylistForm};
use tolocha_ui::controllers::playlists::{
    PlaylistRow, PlaylistsEffect, PlaylistsFocus, PlaylistsView, RowStatus,
};
use tolocha_ui::controllers::settings::{GroupToggle, SettingsEffect, SettingsItem, SettingsView};
use tolocha_ui::controllers::startup::{StartupAction, startup_action};
use tolocha_ui::input::{Action, Direction};

fn row(id: i64, active: bool) -> PlaylistRow {
    PlaylistRow {
        copy_of: String::new(),
        guide: Default::default(),
        id: PlaylistId(id),
        name: format!("L{id}"),
        active,
        status: RowStatus::Ok,
        refresh: RefreshPolicy::OnStartup,
        updated_minutes_ago: Some(5),
    }
}

fn mv(d: Direction) -> Action {
    Action::MoveFocus(d)
}

#[test]
fn switcher_opens_on_the_active_playlist_and_activates() {
    let mut v = PlaylistsView::new(vec![row(1, false), row(2, true)]);
    assert_eq!(
        v.focused(),
        PlaylistsFocus::Row {
            row: 1,
            action: None
        }
    );
    assert_eq!(
        v.apply(Action::Activate),
        PlaylistsEffect::Activate(PlaylistId(2))
    );
    v.apply(mv(Direction::Up));
    v.apply(mv(Direction::Up));
    assert_eq!(v.focused(), PlaylistsFocus::Add);
    assert_eq!(v.apply(Action::Activate), PlaylistsEffect::Add);
    assert_eq!(v.apply(Action::Back), PlaylistsEffect::Close);
    assert_eq!(v.select_row(0), PlaylistsEffect::Activate(PlaylistId(1)));
}

#[test]
fn row_actions() {
    let mut v = PlaylistsView::new(vec![row(1, true)]);
    v.apply(mv(Direction::Right));
    assert_eq!(
        v.apply(Action::Activate),
        PlaylistsEffect::Edit(PlaylistId(1))
    );
    v.apply(mv(Direction::Right));
    assert_eq!(
        v.apply(Action::Activate),
        PlaylistsEffect::RefreshNow(PlaylistId(1))
    );
    v.apply(mv(Direction::Right));
    assert_eq!(
        v.apply(Action::Activate),
        PlaylistsEffect::SetRefresh(PlaylistId(1), RefreshPolicy::Daily)
    );
    v.apply(mv(Direction::Right));
    assert_eq!(
        v.apply(Action::Activate),
        PlaylistsEffect::Delete(PlaylistId(1))
    );
    assert_eq!(v.apply(mv(Direction::Right)), PlaylistsEffect::None);
    for _ in 0..4 {
        v.apply(mv(Direction::Left));
    }
    assert_eq!(
        v.focused(),
        PlaylistsFocus::Row {
            row: 0,
            action: None
        }
    );
    assert_eq!(
        v.select_action(0, 3),
        PlaylistsEffect::Delete(PlaylistId(1))
    );
}

#[test]
fn pointer_add_opens_the_form_wherever_the_focus_is() {
    // On the active row, where the view opens.
    let mut v = PlaylistsView::new(vec![row(1, false), row(2, true)]);
    assert_eq!(v.select_add(), PlaylistsEffect::Add);
    assert_eq!(v.focused(), PlaylistsFocus::Add);

    // On a row button: it must not run that button.
    let mut v = PlaylistsView::new(vec![row(1, true)]);
    for _ in 0..4 {
        v.apply(mv(Direction::Right));
    }
    assert_eq!(v.select_add(), PlaylistsEffect::Add);
    assert_eq!(v.focused(), PlaylistsFocus::Add);
}

#[test]
fn rows_update_keeps_focus_by_id() {
    let mut v = PlaylistsView::new(vec![row(1, false), row(2, true), row(3, false)]);
    v.set_rows(vec![row(2, true), row(3, false)]);
    assert_eq!(
        v.focused(),
        PlaylistsFocus::Row {
            row: 0,
            action: None
        }
    );
    v.apply(mv(Direction::Down));
    v.set_rows(vec![row(2, true)]);
    assert_eq!(
        v.focused(),
        PlaylistsFocus::Row {
            row: 0,
            action: None
        }
    );
    v.set_rows(vec![]);
    assert_eq!(v.focused(), PlaylistsFocus::Add);
}

#[test]
fn settings_change_values_and_groups() {
    let groups = vec![
        GroupToggle {
            norm: "deportes".into(),
            name: "Deportes".into(),
            hidden: false,
        },
        GroupToggle {
            norm: String::new(),
            name: String::new(),
            hidden: true,
        },
    ];
    let mut s = SettingsView::new(Language::Es, StartupChannel::None, groups);
    assert_eq!(s.focused(), SettingsItem::Language);
    assert_eq!(
        s.apply(Action::Activate),
        SettingsEffect::Language(Language::En)
    );
    assert_eq!(s.set_language(Language::En), SettingsEffect::Changed);
    s.apply(mv(Direction::Down));
    assert_eq!(
        s.apply(mv(Direction::Right)),
        SettingsEffect::Startup(StartupChannel::LastWatched)
    );
    s.apply(mv(Direction::Down));
    assert_eq!(s.apply(Action::Activate), SettingsEffect::UpdateCheck(true));
    assert_eq!(s.set_update_check(true), SettingsEffect::Changed);
    s.apply(mv(Direction::Down));
    assert_eq!(s.apply(Action::Activate), SettingsEffect::OpenSharing);
    s.apply(mv(Direction::Down));
    assert_eq!(s.apply(Action::Activate), SettingsEffect::OpenBackup);
    s.apply(mv(Direction::Down));
    assert_eq!(s.apply(Action::Activate), SettingsEffect::OpenAbout);
    s.apply(mv(Direction::Down));
    assert_eq!(
        s.apply(Action::Activate),
        SettingsEffect::GroupHidden {
            norm: "deportes".into(),
            hidden: true
        }
    );
    s.apply(mv(Direction::Down));
    assert_eq!(
        s.apply(mv(Direction::Down)),
        SettingsEffect::None,
        "last item"
    );
    assert_eq!(
        s.toggle_group(1),
        SettingsEffect::GroupHidden {
            norm: String::new(),
            hidden: false
        }
    );
    assert_eq!(s.apply(Action::Back), SettingsEffect::Close);
}

#[test]
fn startup_channel() {
    let entry = |channel| Entry {
        key: "name:uno".parse().unwrap(),
        name: "Uno".into(),
        channel,
    };
    assert_eq!(
        startup_action(StartupChannel::None, None),
        StartupAction::Nothing
    );
    assert_eq!(
        startup_action(StartupChannel::None, Some(entry(Some(3)))),
        StartupAction::Offer(entry(Some(3)))
    );
    assert_eq!(
        startup_action(StartupChannel::LastWatched, Some(entry(Some(3)))),
        StartupAction::Play(3)
    );
    assert_eq!(
        startup_action(StartupChannel::LastWatched, Some(entry(None))),
        StartupAction::Nothing
    );
}

fn stored(id: i64, name: &str, url: &str) -> StoredPlaylist {
    StoredPlaylist {
        id: PlaylistId(id),
        name: PlaylistName::new(name).unwrap(),
        source: StoredSource::Url {
            url: None,
            redacted: RedactedUrl::from_raw(url),
            has_secret: true,
        },
        user_agent: Some("UA".into()),
        referrer: None,
        refresh: RefreshPolicy::Daily,
        last_success_at: None,
        last_attempt: None,
        last_used_at: Timestamp(0),
        content_hash: None,
        guide: Default::default(),
    }
}

#[test]
fn edit_form_keeps_the_source_unless_changed() {
    let row = stored(4, "Casa", "http://u:p@h.tv/l.m3u?token=abc");
    let mut f = PlaylistForm::edit(&row, ["otra".to_owned()]);
    assert_eq!(f.editing(), Some(PlaylistId(4)));
    assert_eq!(f.name(), "Casa");
    assert!(
        !f.url().contains("abc") && !f.url().contains(":p@"),
        "never shows credentials"
    );
    let edit = f.submit_edit().unwrap();
    assert!(edit.source.is_none());
    assert_eq!(
        (edit.name.as_str(), edit.refresh),
        ("Casa", RefreshPolicy::Daily)
    );
    assert_eq!(edit.user_agent.as_deref(), Some("UA"));

    f.set_name("Otra");
    assert_eq!(f.submit_edit().unwrap_err(), FormError::DuplicateName);
    f.set_name("");
    f.set_url("http://new.tv/l.m3u");
    let edit = f.submit_edit().unwrap();
    assert_eq!(edit.name, "Casa", "empty name keeps the old one");
    assert_eq!(
        edit.source.unwrap().to_string(),
        tolocha_core::model::PlaylistSource::from_url(SecretUrl::new("http://new.tv/l.m3u"))
            .to_string()
    );
    f.set_url("not a url");
    assert_eq!(f.submit_edit().unwrap_err(), FormError::InvalidUrl);
}
