//! Every action a view offers has a way with the mouse, the keyboard and a D-pad
//! (SC-008; contracts/input-actions.md).
//!
//! Keyboard and remote keys are checked through `map_key`. Where the D-pad or the pointer use
//! a control on screen, the control is checked to exist in the view and to be wired.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::playback::Seek;
use tolocha_ui::controllers::browse::{GroupRef, Target};
use tolocha_ui::controllers::context_menu::{ContextMenu, MenuEffect, MenuItem, VideoItems};
use tolocha_ui::controllers::long_press::LongPress;
use tolocha_ui::controllers::player::{PanelButton, Player, PlayerEffect, VideoState};
use tolocha_ui::input::{
    Action as A, Direction as D, InputContext as C, Key as K, KeyPress, map_key,
};

/// The keys a TV remote has (colour and media keys aside).
const REMOTE: &[K] = &[
    K::Up,
    K::Down,
    K::Left,
    K::Right,
    K::Enter,
    K::Back,
    K::Menu,
    K::Search,
    K::ChannelUp,
    K::ChannelDown,
];

const BROWSE: &str = include_str!("../ui/views/browse.slint");
const SEARCH: &str = include_str!("../ui/views/search.slint");
const PLAYLISTS: &str = include_str!("../ui/views/playlists.slint");
const SHARING: &str = include_str!("../ui/views/sharing.slint");
const BACKUP: &str = include_str!("../ui/views/backup.slint");
const ABOUT: &str = include_str!("../ui/views/about.slint");
const GRID: &str = include_str!("../ui/views/guide_grid.slint");
const CARD: &str = include_str!("../ui/components/programme_card.slint");
const GUIDE: &str = include_str!("../ui/views/channel_guide.slint");
const SETTINGS: &str = include_str!("../ui/views/settings.slint");
const FORM: &str = include_str!("../ui/views/playlist_form.slint");
const WELCOME: &str = include_str!("../ui/views/welcome.slint");
const PLAYER: &str = include_str!("../ui/views/player.slint");
const TOP_BAR: &str = include_str!("../ui/components/top_bar.slint");
const ROW: &str = include_str!("../ui/components/focus_row.slint");
const CHANNEL_ROW: &str = include_str!("../ui/components/channel_row.slint");
const SIDE: &str = include_str!("../ui/components/side_panel.slint");
const TRACK_MENU: &str = include_str!("../ui/components/track_menu.slint");

#[derive(Debug)]
enum Pad {
    /// A remote key that maps to the action.
    Key(K),
    /// "OK" held.
    Hold,
    /// A focusable control on screen, pressed with "OK": view source and the callback it calls.
    Control(&'static str, &'static str),
    /// Not offered on a TV.
    None,
}

struct Way {
    action: A,
    ctx: C,
    keyboard: KeyPress,
    pad: Pad,
    /// View source and what in it handles the pointer.
    mouse: &'static [(&'static str, &'static str)],
}

fn key(k: K) -> KeyPress {
    KeyPress::plain(k)
}

fn way(
    action: A,
    ctx: C,
    keyboard: KeyPress,
    pad: Pad,
    mouse: &'static [(&'static str, &'static str)],
) -> Way {
    Way {
        action,
        ctx,
        keyboard,
        pad,
        mouse,
    }
}

#[track_caller]
fn check(view: &str, ways: &[Way]) {
    for w in ways {
        let what = format!("{view}: {:?}", w.action);
        assert_eq!(
            map_key(w.keyboard, w.ctx),
            Some(w.action),
            "{what}, keyboard"
        );
        match w.pad {
            Pad::Key(k) => {
                assert!(REMOTE.contains(&k), "{what}: {k:?} is not on a remote");
                assert_eq!(map_key(key(k), w.ctx), Some(w.action), "{what}, remote");
            }
            Pad::Hold => {
                let mut press = LongPress::default();
                press.press();
                assert_eq!(press.timeout(), Some(w.action), "{what}, held OK");
            }
            Pad::Control(source, callback) => {
                assert!(source.contains(callback), "{what}: no control {callback}");
            }
            Pad::None => {}
        }
        for (source, snippet) in w.mouse {
            assert!(source.contains(snippet), "{what}, mouse: no {snippet}");
        }
        assert!(!w.mouse.is_empty(), "{what} has no pointer way");
    }
}

fn move_focus(ctx: C) -> Way {
    way(
        A::MoveFocus(D::Down),
        ctx,
        key(K::Down),
        Pad::Key(K::Down),
        &[(ROW, "touch.has-hover")],
    )
}

fn activate(ctx: C, source: &'static str, snippet: &'static str) -> Way {
    let mouse: &'static [_] = Box::leak(Box::new([(source, snippet)]));
    way(A::Activate, ctx, key(K::Enter), Pad::Key(K::Enter), mouse)
}

fn back(ctx: C, source: &'static str, snippet: &'static str) -> Way {
    let mouse: &'static [_] = Box::leak(Box::new([(source, snippet)]));
    way(A::Back, ctx, key(K::Escape), Pad::Key(K::Back), mouse)
}

#[test]
fn browse() {
    check(
        "browse",
        &[
            move_focus(C::Browse),
            activate(C::Browse, BROWSE, "BrowseBridge.channel-clicked(i)"),
            back(C::Browse, ROW, "PointerBridge.back()"),
            way(
                A::ContextMenu,
                C::Browse,
                key(K::Menu),
                Pad::Hold,
                &[
                    (BROWSE, "BrowseBridge.channel-menu(i)"),
                    (ROW, "PointerEventButton.right"),
                    (CHANNEL_ROW, "long-press: true"),
                ],
            ),
            way(
                A::OpenSearch,
                C::Browse,
                key(K::Char('/')),
                Pad::Control(TOP_BAR, "search()"),
                &[(BROWSE, "BrowseBridge.search()")],
            ),
            way(
                A::OpenPlaylistSwitcher,
                C::Browse,
                key(K::Char('l')),
                Pad::Control(TOP_BAR, "playlists()"),
                &[(BROWSE, "BrowseBridge.playlists()")],
            ),
            way(
                A::Settings,
                C::Browse,
                key(K::Char('s')),
                Pad::Control(TOP_BAR, "settings()"),
                &[(BROWSE, "BrowseBridge.settings()")],
            ),
            way(
                A::ToggleFavorite,
                C::Browse,
                key(K::Char('b')),
                // Through the context menu.
                Pad::Control(BROWSE, "BrowseBridge.channel-menu(i)"),
                &[(BROWSE, "BrowseBridge.star-clicked(i)")],
            ),
            way(
                A::MoveItem(D::Up),
                C::Moving,
                key(K::Up),
                Pad::Key(K::Up),
                &[(BROWSE, "BrowseBridge.channel-dropped")],
            ),
        ],
    );
}

#[test]
fn player() {
    check(
        "player",
        &[
            way(
                A::ChannelPrev,
                C::Playback,
                key(K::PageUp),
                Pad::Key(K::ChannelUp),
                &[(PLAYER, "PanelButton.previous"), (PLAYER, "scroll-event")],
            ),
            way(
                A::ChannelNext,
                C::Playback,
                key(K::PageDown),
                Pad::Key(K::ChannelDown),
                &[(PLAYER, "PanelButton.next")],
            ),
            way(
                A::ShowOverlay,
                C::Playback,
                key(K::Enter),
                Pad::Key(K::Enter),
                &[
                    (PLAYER, "PlayerBridge.pointer-moved()"),
                    (PLAYER, "PlayerBridge.clicked()"),
                ],
            ),
            back(C::Playback, PLAYER, "PanelButton.back"),
            way(
                A::ToggleFavorite,
                C::Playback,
                key(K::Char('b')),
                Pad::Control(PLAYER, "PanelButton.favorite"),
                &[(PLAYER, "PanelButton.favorite")],
            ),
            way(
                A::DigitInput(5),
                C::Playback,
                key(K::Char('5')),
                Pad::Control(PLAYER, "PlayerBridge.keypad-clicked(i)"),
                &[(PLAYER, "PlayerBridge.control-clicked(root.line, column)")],
            ),
            way(
                A::ToggleFullscreen,
                C::Playback,
                key(K::F11),
                Pad::None,
                &[(PLAYER, "PlayerBridge.double-clicked()")],
            ),
            // The error panel.
            activate(C::Panel, PLAYER, "PlayerBridge.retry()"),
            way(
                A::MoveFocus(D::Right),
                C::Panel,
                key(K::Right),
                Pad::Key(K::Right),
                &[(PLAYER, "PlayerBridge.next()")],
            ),
        ],
    );
}

/// A player action with its button on the panel: the way of the pointer, and of the D-pad.
fn on_panel(action: A, keyboard: K, button: &'static str) -> Way {
    let mouse: &'static [_] = Box::leak(Box::new([(PLAYER, button)]));
    way(
        action,
        C::Playback,
        key(keyboard),
        Pad::Control(PLAYER, button),
        mouse,
    )
}

/// The actions of specification 003 (SC-001, FR-004). Full screen has no way on a TV.
#[test]
fn playback_controls() {
    let seek = |action, k, button: &'static str| {
        let mouse: &'static [_] = Box::leak(Box::new([(PLAYER, button)]));
        way(action, C::Playback, key(k), Pad::Key(k), mouse)
    };
    check(
        "playback",
        &[
            seek(A::SeekBack, K::Left, "PanelButton.seek-back"),
            seek(A::SeekForward, K::Right, "PanelButton.seek-forward"),
            on_panel(A::TogglePause, K::Space, "PanelButton.pause"),
            on_panel(A::ToggleMute, K::Char('m'), "PanelButton.mute"),
            on_panel(A::ToggleInfo, K::Char('i'), "PanelButton.info"),
            on_panel(A::ToggleSideList, K::Char('c'), "PanelButton.channels"),
            on_panel(A::OpenAudioMenu, K::Char('a'), "PanelButton.audio"),
            on_panel(A::OpenSubtitleMenu, K::Char('s'), "PanelButton.subtitles"),
            way(
                A::ToggleFullscreen,
                C::Playback,
                key(K::Char('f')),
                Pad::None,
                &[(PLAYER, "PanelButton.fullscreen")],
            ),
        ],
    );
}

#[test]
fn side_list_and_track_menu() {
    check(
        "side list",
        &[
            move_focus(C::SideList),
            activate(C::SideList, SIDE, "BrowseBridge.channel-clicked(i)"),
            back(C::SideList, SIDE, "root.close()"),
            way(
                A::ContextMenu,
                C::SideList,
                key(K::Menu),
                Pad::Hold,
                &[(SIDE, "BrowseBridge.channel-menu(i)")],
            ),
            way(
                A::ToggleFavorite,
                C::SideList,
                key(K::Char('b')),
                // Through the context menu.
                Pad::Control(SIDE, "BrowseBridge.channel-menu(i)"),
                &[(SIDE, "BrowseBridge.star-clicked(i)")],
            ),
        ],
    );
    check(
        "track menu",
        &[
            move_focus(C::TrackMenu),
            activate(C::TrackMenu, TRACK_MENU, "root.chosen(i)"),
            back(C::TrackMenu, TRACK_MENU, "root.close()"),
        ],
    );
}

/// The D-pad reaches each button of both panel rows and pressing it does its action.
#[test]
fn every_panel_button_is_reachable_with_a_dpad() {
    // With a guide, so that its button is there too.
    let mut with_guide = Player::new(vec![1], 1);
    with_guide.set_schedule_button(true);
    with_guide.set_guide_button(true);
    let rows = with_guide.panel_rows();
    for (row, buttons) in rows.iter().enumerate() {
        for (column, button) in buttons.iter().enumerate() {
            let mut p = Player::new(vec![1, 2, 3], 2);
            p.set_schedule_button(true);
            p.set_guide_button(true);
            // OK opens the panel; then up or down to the row, and left and right along it.
            p.apply(map_key(key(K::Enter), p.input_context()).unwrap());
            if row == 1 {
                p.apply(map_key(key(K::Down), p.input_context()).unwrap());
            }
            for _ in 0..16 {
                p.apply(map_key(key(K::Left), p.input_context()).unwrap());
            }
            for _ in 0..column {
                p.apply(map_key(key(K::Right), p.input_context()).unwrap());
            }
            assert_eq!(p.panel_focus(), Some((row, column)), "{button:?}");
            let effect = p.apply(map_key(key(K::Enter), p.input_context()).unwrap());
            match button {
                PanelButton::Back => assert_eq!(effect, PlayerEffect::Back(2)),
                PanelButton::Previous => assert_eq!(effect, PlayerEffect::Play(1)),
                PanelButton::Next => assert_eq!(effect, PlayerEffect::Play(3)),
                PanelButton::Channels => assert_eq!(effect, PlayerEffect::OpenSideList),
                PanelButton::Favorite => assert_eq!(effect, PlayerEffect::ToggleFavorite(2)),
                PanelButton::Keypad => assert_eq!(p.keypad(), Some(0)),
                PanelButton::SeekBack => assert_eq!(effect, PlayerEffect::Seek(Seek::Back)),
                PanelButton::Pause => assert_eq!(effect, PlayerEffect::TogglePause),
                PanelButton::SeekForward => assert_eq!(effect, PlayerEffect::Seek(Seek::Forward)),
                PanelButton::Mute => assert_eq!(effect, PlayerEffect::SetMuted(true)),
                PanelButton::Info => assert_eq!(effect, PlayerEffect::ShowProgramme),
                PanelButton::Audio | PanelButton::Subtitles => {
                    assert_eq!(p.input_context(), C::TrackMenu);
                }
                PanelButton::Fullscreen => assert_eq!(effect, PlayerEffect::ToggleFullscreen),
                PanelButton::Schedule => assert_eq!(effect, PlayerEffect::OpenSchedule(2)),
                PanelButton::Guide => assert_eq!(effect, PlayerEffect::OpenGrid),
                // Only on videos.
                PanelButton::Restart => assert_eq!(effect, PlayerEffect::SeekTo(0)),
            }
        }
    }
}

#[test]
fn search_playlists_settings_and_forms() {
    check(
        "search",
        &[
            move_focus(C::Browse),
            activate(C::Browse, SEARCH, "SearchBridge.result-clicked(i)"),
            back(C::Browse, SEARCH, "SearchBridge.close()"),
        ],
    );
    check(
        "playlists",
        &[
            move_focus(C::Browse),
            activate(C::Browse, PLAYLISTS, "PlaylistsBridge.row-clicked(i)"),
            back(C::Browse, PLAYLISTS, "PlaylistsBridge.close()"),
        ],
    );
    check(
        "settings",
        &[
            move_focus(C::Browse),
            activate(C::Browse, SETTINGS, "SettingsBridge.group-toggled(i)"),
            back(C::Browse, SETTINGS, "SettingsBridge.close()"),
        ],
    );
    check(
        "form",
        &[
            move_focus(C::Browse),
            activate(C::Browse, FORM, "FormBridge.save()"),
            back(C::Browse, FORM, "FormBridge.cancel()"),
        ],
    );
    check(
        "welcome",
        &[activate(C::Browse, WELCOME, "WelcomeBridge.add-playlist()")],
    );
}

// Specification 004, SC-001: the bar, the end of a video, "from the start" and the marks, with
// the pointer, the keyboard and a D-pad alone.

const SEEK_BAR: &str = include_str!("../ui/components/seek_bar.slint");
const END_PANEL: &str = include_str!("../ui/components/end_panel.slint");
const CONTEXT_MENU: &str = include_str!("../ui/components/context_menu.slint");

#[test]
fn the_position_bar() {
    check(
        "bar",
        &[
            way(
                A::MoveFocus(D::Up),
                C::Video,
                key(K::Up),
                Pad::Key(K::Up),
                &[(PLAYER, "PlayerBridge.clicked()")],
            ),
            way(
                A::SeekForward,
                C::Bar,
                key(K::Right),
                Pad::Key(K::Right),
                &[
                    (SEEK_BAR, "pointer-event"),
                    (PLAYER, "PlayerBridge.seek(fraction)"),
                ],
            ),
            way(
                A::SeekBack,
                C::Video,
                key(K::Left),
                Pad::Key(K::Left),
                &[(PLAYER, "PlayerBridge.control-clicked")],
            ),
            activate(C::Bar, PLAYER, "PlayerBridge.seek(fraction)"),
            back(C::Bar, PLAYER, "PointerBridge.back()"),
        ],
    );
}

#[test]
fn the_end_of_a_video_with_every_way_in() {
    for index in 0..4 {
        let mut p = Player::new(vec![1, 2, 3], 2);
        p.ended(p.following());
        for _ in 0..index {
            p.apply(map_key(key(K::Right), p.input_context()).unwrap());
        }
        assert_eq!(p.end_focus(), Some(index));
        let effect = p.apply(map_key(key(K::Enter), p.input_context()).unwrap());
        assert_eq!(
            effect,
            [
                PlayerEffect::Play(3),
                PlayerEffect::Changed,
                PlayerEffect::SeeAgain,
                PlayerEffect::Back(2),
            ][index]
        );
    }
    assert!(PLAYER.contains("PlayerBridge.end-clicked(index)"));
    assert!(END_PANEL.contains("clicked => { root.chosen(i); }"));
}

#[test]
fn from_the_start_and_the_marks() {
    // The panel button of a video, for the pointer and the D-pad; Home on a keyboard.
    let mut p = Player::new(vec![1], 1);
    p.set_video(Some(VideoState {
        duration_ms: 60_000,
        shown_ms: 0,
        loaded: (0, 0),
        pending: false,
    }));
    assert!(p.panel_rows()[0].contains(&PanelButton::Restart));
    assert_eq!(map_key(key(K::Home), C::Video), Some(A::Restart));

    // The menu opens with the pointer, the menu key or "OK" held (see `browse`), and each of
    // its items is reached with up, down and "OK".
    let all = VideoItems {
        resumable: true,
        can_mark_watched: true,
        can_mark_unwatched: true,
    };
    let target = Target {
        key: "name:uno".parse().unwrap(),
        name: "Uno".into(),
        channel: Some(0),
        group: GroupRef::Playlist(0),
        row: 0,
    };
    let items = ContextMenu::for_target(target.clone(), false, 0, all)
        .unwrap()
        .items()
        .to_vec();
    for wanted in [
        MenuItem::FromStart,
        MenuItem::MarkWatched,
        MenuItem::MarkUnwatched,
    ] {
        let mut menu = ContextMenu::for_target(target.clone(), false, 0, all).unwrap();
        for _ in 0..items.iter().position(|&i| i == wanted).unwrap() {
            menu.apply(map_key(key(K::Down), C::Browse).unwrap());
        }
        assert_eq!(
            menu.apply(map_key(key(K::Enter), C::Browse).unwrap()),
            MenuEffect::Chosen(wanted)
        );
    }
    assert!(CONTEXT_MENU.contains("MenuBridge.chosen(i)"));
}

#[test]
fn settings_rows_are_marked_by_name() {
    for row in [
        "language",
        "startup",
        "update-check",
        "guide",
        "sharing",
        "backup",
        "about",
        "group",
    ] {
        let name = format!("SettingsFocusKind.{row}");
        assert!(SETTINGS.contains(&name), "{name}");
    }
}

/// Specification 005: the "About" page.
#[test]
fn about_page() {
    check(
        "about",
        &[
            move_focus(C::Browse),
            activate(C::Browse, ABOUT, "AboutBridge.button-clicked("),
            back(C::Browse, ABOUT, "AboutBridge.close()"),
        ],
    );
}

/// Specification 005, block D: the "Backup" page and the way to it from the first screen.
#[test]
fn backup_page() {
    check(
        "backup",
        &[
            move_focus(C::Browse),
            activate(C::Browse, BACKUP, "BackupBridge.clicked("),
            back(
                C::Browse,
                BACKUP,
                "BackupBridge.clicked(BackupFocusKind.cancel)",
            ),
        ],
    );
    check(
        "import on a new device",
        &[
            move_focus(C::Browse),
            activate(C::Browse, WELCOME, "WelcomeBridge.import-backup()"),
        ],
    );
    assert!(SETTINGS.contains("SettingsBridge.open-backup()"));
    // Every button of the page has the focus ring and a way to be clicked.
    for button in [
        "export", "import", "back", "show", "accept", "cancel", "combine", "replace",
    ] {
        let focus = format!("root.focused == BackupFocusKind.{button}");
        let click = format!("BackupBridge.clicked(BackupFocusKind.{button})");
        assert!(BACKUP.contains(&focus), "{focus}");
        assert!(BACKUP.contains(&click), "{click}");
    }
}

/// Specification 005, block B: the "Sharing" page.
#[test]
fn sharing_page() {
    check(
        "sharing",
        &[
            move_focus(C::Browse),
            activate(C::Browse, SHARING, "SharingBridge.clicked("),
            back(
                C::Browse,
                SHARING,
                "SharingBridge.clicked(SharingFocusKind.cancel, 0)",
            ),
        ],
    );
    assert!(SETTINGS.contains("SettingsBridge.open-sharing()"));
    for button in [
        "show", "enter", "back", "accept", "cancel", "found", "remove", "add", "sync-now",
        "rename", "leave", "save",
    ] {
        let focus = format!("root.focused == SharingFocusKind.{button}");
        let click = format!("SharingBridge.clicked(SharingFocusKind.{button},");
        assert!(SHARING.contains(&focus), "{focus}");
        assert!(SHARING.contains(&click), "{click}");
    }
    assert!(SHARING.contains("SharingBridge.clicked(SharingFocusKind.key, key)"));
}

/// Specification 005, US2: the programmes of a channel and the data of one.
#[test]
fn channel_guide() {
    check(
        "channel guide",
        &[
            move_focus(C::Guide),
            activate(C::Guide, GUIDE, "GuideBridge.row-clicked(i)"),
            back(C::Guide, GUIDE, "GuideBridge.close()"),
            way(
                A::Now,
                C::Guide,
                key(K::Home),
                // The button "Now" is one of the focused ways: left and right change the day.
                Pad::Control(GUIDE, "GuideBridge.now()"),
                &[(GUIDE, "GuideBridge.now()")],
            ),
        ],
    );
}

/// Specification 005, US3: the grid of a folder.
#[test]
fn programme_grid() {
    check(
        "grid",
        &[
            move_focus(C::Guide),
            activate(C::Guide, GRID, "GridBridge.cell-clicked(r, c)"),
            back(C::Guide, GRID, "GridBridge.close()"),
            way(
                A::ContextMenu,
                C::Guide,
                key(K::Menu),
                Pad::Hold,
                &[(GRID, "GridBridge.cell-data(r, c)")],
            ),
            way(
                A::Now,
                C::Guide,
                key(K::Home),
                Pad::Control(GRID, "GridBridge.now()"),
                &[(GRID, "GridBridge.now()")],
            ),
        ],
    );
}

/// Specification 005, FR-012: the data of a programme.
#[test]
fn programme_card() {
    check(
        "card",
        &[
            move_focus(C::Guide),
            activate(C::Guide, CARD, "CardBridge.clicked(i)"),
            back(C::Guide, CARD, "CardBridge.clicked(i)"),
        ],
    );
}
