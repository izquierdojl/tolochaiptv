//! T032 — key → action mapping per context (contracts/input-actions.md).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_ui::input::{
    Action as A, Direction as D, InputContext as C, Key as K, KeyPress, map_key,
};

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
    for ctx in [C::Browse, C::Playback, C::TextInput, C::Moving] {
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
    assert_eq!(k(K::Char('f'), C::Browse), Some(A::ToggleFavorite));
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
    assert_eq!(k(K::Char('i'), C::Playback), Some(A::ShowOverlay));
    assert_eq!(
        k(K::ChannelUp, C::Browse),
        Some(A::ChannelPrev),
        "remote channel keys work over the overlay"
    );
}

#[test]
fn text_fields_keep_printable_keys() {
    for c in ['f', 'l', 's', '/', '3', 'a'] {
        assert_eq!(k(K::Char(c), C::TextInput), None);
    }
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
    ];
    let mut reached = std::collections::HashSet::new();
    for ctx in [C::Browse, C::Playback, C::TextInput, C::Moving] {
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
    ];
    for a in all {
        assert!(
            reached.contains(&std::mem::discriminant(&a)),
            "{a:?} has no key"
        );
    }
}
