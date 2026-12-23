//! T032 — key → action mapping per context (contracts/input-actions.md).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_ui::input::{
    Action as A, Direction as D, InputContext as C, Key as K, KeyPress, map_key,
};

const ALL: [C; 11] = [
    C::End,
    C::Video,
    C::Bar,
    C::Browse,
    C::Playback,
    C::Panel,
    C::SideList,
    C::TrackMenu,
    C::TextInput,
    C::Moving,
    C::Guide,
];

/// The contexts of the player with something playing: not the end of a video.
const PLAYER: [C; 6] = [
    C::Playback,
    C::Video,
    C::Bar,
    C::Panel,
    C::SideList,
    C::TrackMenu,
];

fn k(key: K, ctx: C) -> Option<A> {
    map_key(KeyPress::plain(key), ctx)
}

#[test]
fn browse_navigation_and_activation() {
    assert_eq!(k(K::Up, C::Browse), Some(A::MoveFocus(D::Up)));
    assert_eq!(k(K::Right, C::Browse), Some(A::MoveFocus(D::Right)));
    assert_eq!(k(K::Tab, C::Browse), Some(A::MoveFocus(D::Next)));
    assert_eq!(
        map_key(
            KeyPress {
                key: K::Tab,
                shift: true,
                ctrl: false
            },
            C::Browse
        ),
        Some(A::MoveFocus(D::Previous))
    );
    assert_eq!(k(K::Backtab, C::Browse), Some(A::MoveFocus(D::Previous)));
    assert_eq!(k(K::Enter, C::Browse), Some(A::Activate));
    assert_eq!(k(K::Space, C::Browse), Some(A::Activate));
}

#[test]
fn back_everywhere() {
    for ctx in ALL {
        assert_eq!(k(K::Escape, ctx), Some(A::Back), "{ctx:?}");
        assert_eq!(k(K::Back, ctx), Some(A::Back), "{ctx:?}");
    }
    assert_eq!(k(K::Backspace, C::Browse), Some(A::Back));
    assert_eq!(k(K::Backspace, C::TextInput), None, "deletes text instead");
}

#[test]
fn shortcuts() {
    assert_eq!(k(K::Char('/'), C::Browse), Some(A::OpenSearch));
    assert_eq!(k(K::Search, C::Browse), Some(A::OpenSearch));
    assert_eq!(
        map_key(
            KeyPress {
                key: K::Char('f'),
                shift: false,
                ctrl: true
            },
            C::Browse
        ),
        Some(A::OpenSearch)
    );
    assert_eq!(k(K::Char('f'), C::Browse), Some(A::ToggleFullscreen));
    assert_eq!(k(K::Char('b'), C::Browse), Some(A::ToggleFavorite));
    assert_eq!(
        map_key(
            KeyPress {
                key: K::Char('b'),
                shift: false,
                ctrl: true
            },
            C::Browse
        ),
        None
    );
    assert_eq!(k(K::Char('l'), C::Browse), Some(A::OpenPlaylistSwitcher));
    assert_eq!(k(K::Char('s'), C::Browse), Some(A::Settings));
    assert_eq!(k(K::Menu, C::Browse), Some(A::ContextMenu));
    assert_eq!(
        map_key(
            KeyPress {
                key: K::F10,
                shift: true,
                ctrl: false
            },
            C::Browse
        ),
        Some(A::ContextMenu)
    );
    assert_eq!(k(K::F10, C::Browse), None);
    assert_eq!(k(K::F11, C::Playback), Some(A::ToggleFullscreen));
    assert_eq!(k(K::Char('7'), C::Browse), Some(A::DigitInput(7)));
    assert_eq!(k(K::Char('0'), C::Playback), Some(A::DigitInput(0)));
}

#[test]
fn playback_zaps_and_shows_the_overlay() {
    for key in [K::Up, K::PageUp, K::ChannelUp] {
        assert_eq!(k(key, C::Playback), Some(A::ChannelPrev));
    }
    for key in [K::Down, K::PageDown, K::ChannelDown] {
        assert_eq!(k(key, C::Playback), Some(A::ChannelNext));
    }
    assert_eq!(k(K::Enter, C::Playback), Some(A::ShowOverlay));
    for ctx in [C::Panel, C::SideList, C::TrackMenu] {
        for key in [K::PageUp, K::ChannelUp] {
            assert_eq!(k(key, ctx), Some(A::ChannelPrev), "{ctx:?}");
        }
        for key in [K::PageDown, K::ChannelDown] {
            assert_eq!(k(key, ctx), Some(A::ChannelNext), "{ctx:?}");
        }
    }
}

/// contracts/input-actions.md, "Teclas por contexto" (specification 003).
#[test]
fn player_keys_by_context() {
    assert_eq!(k(K::Left, C::Playback), Some(A::SeekBack));
    assert_eq!(k(K::Right, C::Playback), Some(A::SeekForward));
    assert_eq!(k(K::Space, C::Playback), Some(A::TogglePause));
    for ctx in [C::Panel, C::SideList] {
        for (key, direction) in [
            (K::Left, D::Left),
            (K::Right, D::Right),
            (K::Up, D::Up),
            (K::Down, D::Down),
        ] {
            assert_eq!(k(key, ctx), Some(A::MoveFocus(direction)), "{ctx:?}");
        }
    }
    assert_eq!(k(K::Up, C::TrackMenu), Some(A::MoveFocus(D::Up)));
    assert_eq!(k(K::Down, C::TrackMenu), Some(A::MoveFocus(D::Down)));
    assert_eq!(k(K::Left, C::TrackMenu), None);
    for ctx in [C::Panel, C::SideList, C::TrackMenu] {
        assert_eq!(k(K::Enter, ctx), Some(A::Activate), "{ctx:?}");
        assert_eq!(k(K::Space, ctx), Some(A::Activate), "{ctx:?}");
    }
    for ctx in ALL {
        if ctx == C::TextInput {
            continue;
        }
        assert_eq!(k(K::Pause, ctx).is_some(), PLAYER.contains(&ctx), "{ctx:?}");
    }
    for ctx in PLAYER {
        assert_eq!(k(K::Pause, ctx), Some(A::TogglePause));
        for (c, action) in [
            ('f', A::ToggleFullscreen),
            ('m', A::ToggleMute),
            ('i', A::ToggleInfo),
            ('c', A::ToggleSideList),
            ('a', A::OpenAudioMenu),
            ('s', A::OpenSubtitleMenu),
        ] {
            assert_eq!(k(K::Char(c), ctx), Some(action), "{ctx:?} {c}");
        }
    }
    for ctx in [C::Playback, C::Panel, C::SideList] {
        assert_eq!(k(K::Char('b'), ctx), Some(A::ToggleFavorite));
        assert_eq!(k(K::Char('4'), ctx), Some(A::DigitInput(4)));
    }
    assert_eq!(k(K::Char('b'), C::TrackMenu), None);
    assert_eq!(k(K::Char('4'), C::TrackMenu), None);
    assert_eq!(k(K::Menu, C::SideList), Some(A::ContextMenu));
}

#[test]
fn player_only_keys_do_nothing_elsewhere() {
    for c in ['m', 'i', 'c', 'a'] {
        assert_eq!(k(K::Char(c), C::Browse), None, "{c}");
    }
    assert_eq!(k(K::Char('f'), C::Moving), Some(A::ToggleFullscreen));
}

#[test]
fn text_fields_keep_printable_keys() {
    for c in ['f', 'b', 'l', 's', '/', '3', 'a', 'm', 'c', 'i'] {
        assert_eq!(k(K::Char(c), C::TextInput), None);
    }
    assert_eq!(k(K::Space, C::TextInput), None);
    assert_eq!(k(K::Pause, C::TextInput), None);
    assert_eq!(k(K::F11, C::TextInput), Some(A::ToggleFullscreen));
    assert_eq!(k(K::Down, C::TextInput), Some(A::MoveFocus(D::Down)));
    assert_eq!(k(K::Enter, C::TextInput), Some(A::Activate));
}

#[test]
fn moving_mode() {
    assert_eq!(k(K::Up, C::Moving), Some(A::MoveItem(D::Up)));
    assert_eq!(k(K::Down, C::Moving), Some(A::MoveItem(D::Down)));
    assert_eq!(k(K::Enter, C::Moving), Some(A::Activate));
    assert_eq!(k(K::Escape, C::Moving), Some(A::Back));
}

#[test]
fn slint_key_text_conversion() {
    use slint::platform::Key as S;
    let text = |k: S| char::from(k).to_string();
    assert_eq!(K::from_slint(&text(S::UpArrow)), Some(K::Up));
    assert_eq!(K::from_slint(&text(S::Return)), Some(K::Enter));
    assert_eq!(K::from_slint(&text(S::Back)), Some(K::Back));
    assert_eq!(K::from_slint(&text(S::Menu)), Some(K::Menu));
    assert_eq!(K::from_slint(&text(S::F11)), Some(K::F11));
    assert_eq!(K::from_slint(&text(S::Pause)), Some(K::Pause));
    assert_eq!(K::from_slint("F"), Some(K::Char('f')));
    assert_eq!(K::from_slint("ñ"), Some(K::Char('ñ')));
    assert_eq!(K::from_slint(&text(S::F5)), None);
    assert_eq!(K::from_slint(&text(S::Shift)), None);
    assert_eq!(K::from_slint(""), None);
    assert_eq!(K::from_slint("ab"), None);
}

/// SC-008: every action reachable from the keyboard/remote in at least one context.
#[test]
fn every_action_has_a_key() {
    let keys = [
        K::Up,
        K::Down,
        K::Left,
        K::Right,
        K::Enter,
        K::Space,
        K::Escape,
        K::Backspace,
        K::Tab,
        K::Backtab,
        K::Menu,
        K::Back,
        K::PageUp,
        K::PageDown,
        K::F10,
        K::F11,
        K::ChannelUp,
        K::ChannelDown,
        K::Search,
        K::Char('/'),
        K::Char('f'),
        K::Char('l'),
        K::Char('s'),
        K::Char('i'),
        K::Char('5'),
        K::Pause,
        K::Char('b'),
        K::Char('m'),
        K::Char('c'),
        K::Char('a'),
        K::Char('g'),
        K::Home,
    ];
    let mut reached = std::collections::HashSet::new();
    for ctx in ALL {
        for key in keys {
            for (shift, ctrl) in [(false, false), (true, false), (false, true)] {
                if let Some(a) = map_key(KeyPress { key, shift, ctrl }, ctx) {
                    reached.insert(std::mem::discriminant(&a));
                }
            }
        }
    }
    let all = [
        A::MoveFocus(D::Up),
        A::Activate,
        A::Back,
        A::ContextMenu,
        A::OpenSearch,
        A::OpenPlaylistSwitcher,
        A::ToggleFavorite,
        A::ChannelPrev,
        A::ChannelNext,
        A::DigitInput(0),
        A::ShowOverlay,
        A::MoveItem(D::Up),
        A::ToggleFullscreen,
        A::Settings,
        A::SeekBack,
        A::SeekForward,
        A::TogglePause,
        A::Guide,
        A::Now,
        A::ToggleMute,
        A::ToggleInfo,
        A::ToggleSideList,
        A::OpenAudioMenu,
        A::OpenSubtitleMenu,
    ];
    for a in all {
        assert!(
            reached.contains(&std::mem::discriminant(&a)),
            "{a:?} has no key"
        );
    }
}

// Specification 004: a video with nothing focused, and its bar.

#[test]
fn a_video_opens_its_panel_instead_of_changing_entry() {
    assert_eq!(k(K::Up, C::Video), Some(A::MoveFocus(D::Up)));
    assert_eq!(k(K::Down, C::Video), Some(A::MoveFocus(D::Down)));
    assert_eq!(k(K::Enter, C::Video), Some(A::ShowOverlay));
    for ctx in [C::Video, C::Bar] {
        assert_eq!(k(K::Left, ctx), Some(A::SeekBack), "{ctx:?}");
        assert_eq!(k(K::Right, ctx), Some(A::SeekForward), "{ctx:?}");
        assert_eq!(k(K::Space, ctx), Some(A::TogglePause), "{ctx:?}");
        assert_eq!(k(K::Pause, ctx), Some(A::TogglePause), "{ctx:?}");
        assert_eq!(k(K::Home, ctx), Some(A::Restart), "{ctx:?}");
        assert_eq!(k(K::Backspace, ctx), Some(A::Back), "{ctx:?}");
        for key in [K::PageUp, K::ChannelUp] {
            assert_eq!(k(key, ctx), Some(A::ChannelPrev), "{ctx:?}");
        }
        for key in [K::PageDown, K::ChannelDown] {
            assert_eq!(k(key, ctx), Some(A::ChannelNext), "{ctx:?}");
        }
        assert_eq!(k(K::Char('7'), ctx), Some(A::DigitInput(7)), "{ctx:?}");
        assert_eq!(k(K::Char('c'), ctx), Some(A::ToggleSideList), "{ctx:?}");
        assert_eq!(k(K::Char('a'), ctx), Some(A::OpenAudioMenu), "{ctx:?}");
    }
    assert_eq!(k(K::Up, C::Bar), Some(A::MoveFocus(D::Up)));
    assert_eq!(k(K::Down, C::Bar), Some(A::MoveFocus(D::Down)));
    assert_eq!(k(K::Enter, C::Bar), Some(A::Activate));
}

#[test]
fn home_means_nothing_on_a_live_channel() {
    for ctx in [C::Playback, C::Panel, C::SideList, C::TrackMenu] {
        assert_eq!(k(K::Home, ctx), None, "{ctx:?}");
    }
}

/// The options shown when a video ends.
#[test]
fn the_end_of_a_video() {
    assert_eq!(k(K::Left, C::End), Some(A::MoveFocus(D::Left)));
    assert_eq!(k(K::Right, C::End), Some(A::MoveFocus(D::Right)));
    assert_eq!(k(K::Up, C::End), None);
    assert_eq!(k(K::Down, C::End), None);
    assert_eq!(k(K::Enter, C::End), Some(A::Activate));
    assert_eq!(k(K::Space, C::End), Some(A::Activate));
    assert_eq!(k(K::Pause, C::End), None);
    assert_eq!(k(K::Home, C::End), Some(A::Restart));
    assert_eq!(k(K::Backspace, C::End), Some(A::Back));
    assert_eq!(k(K::Escape, C::End), Some(A::Back));
    for key in [K::PageUp, K::ChannelUp] {
        assert_eq!(k(key, C::End), Some(A::ChannelPrev));
    }
    for key in [K::PageDown, K::ChannelDown] {
        assert_eq!(k(key, C::End), Some(A::ChannelNext));
    }
    assert_eq!(k(K::Char('7'), C::End), Some(A::DigitInput(7)));
    assert_eq!(k(K::Char('f'), C::End), Some(A::ToggleFullscreen));
    assert_eq!(k(K::Char('c'), C::End), Some(A::ToggleSideList));
    assert_eq!(k(K::Char('b'), C::End), Some(A::ToggleFavorite));
    for key in ['m', 'i', 'a', 's'] {
        assert_eq!(k(K::Char(key), C::End), None, "{key}");
    }
}
