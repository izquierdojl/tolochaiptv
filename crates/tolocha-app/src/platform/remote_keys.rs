//! Remote control keys that Slint drops on Android (T037, research.md R-01), as the keys of the
//! input contract: channel keys change channel, search opens the search and info shows the panel.

use slint::SharedString;
use slint::platform::Key;

// android.view.KeyEvent key codes.
const SEARCH: i32 = 84;
const MEDIA_PLAY_PAUSE: i32 = 85;
const MEDIA_NEXT: i32 = 87;
const MEDIA_PREVIOUS: i32 = 88;
const MEDIA_PLAY: i32 = 126;
const MEDIA_PAUSE: i32 = 127;
const INFO: i32 = 165;
const GUIDE: i32 = 172;
const CHANNEL_UP: i32 = 166;
const CHANNEL_DOWN: i32 = 167;
const MEDIA_TOP_MENU: i32 = 226;
const TV_MEDIA_CONTEXT_MENU: i32 = 257;

/// The text of the Slint key event for an Android key code.
///
/// Slint has no "channel" key: Page Up/Down are the keys that mean the previous and the next
/// channel while playing.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn key_text(key_code: i32) -> Option<SharedString> {
    Some(match key_code {
        CHANNEL_UP | MEDIA_PREVIOUS => Key::PageUp.into(),
        CHANNEL_DOWN | MEDIA_NEXT => Key::PageDown.into(),
        SEARCH => "/".into(),
        // Play and Pause alone also toggle: the player has a single pause state.
        MEDIA_PLAY_PAUSE | MEDIA_PLAY | MEDIA_PAUSE => Key::Pause.into(),
        INFO => "i".into(),
        GUIDE => "g".into(),
        MEDIA_TOP_MENU | TV_MEDIA_CONTEXT_MENU => Key::Menu.into(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use tolocha_ui::input::{Action, InputContext, Key as UiKey, KeyPress, map_key};

    use super::*;

    fn action(key_code: i32, context: InputContext) -> Option<Action> {
        let text = key_text(key_code)?;
        map_key(KeyPress::plain(UiKey::from_slint(&text)?), context)
    }

    #[test]
    fn play_and_pause_keys_toggle_the_pause() {
        for code in [MEDIA_PLAY_PAUSE, MEDIA_PLAY, MEDIA_PAUSE] {
            assert_eq!(
                action(code, InputContext::Playback),
                Some(Action::TogglePause)
            );
        }
    }

    #[test]
    fn channel_keys_change_channel_while_playing() {
        assert_eq!(
            action(CHANNEL_UP, InputContext::Playback),
            Some(Action::ChannelPrev)
        );
        assert_eq!(
            action(CHANNEL_DOWN, InputContext::Playback),
            Some(Action::ChannelNext)
        );
        assert_eq!(
            action(MEDIA_NEXT, InputContext::Playback),
            Some(Action::ChannelNext)
        );
    }

    #[test]
    fn search_and_info_keys_have_their_action() {
        assert_eq!(
            action(SEARCH, InputContext::Browse),
            Some(Action::OpenSearch)
        );
        assert_eq!(
            action(SEARCH, InputContext::Playback),
            Some(Action::OpenSearch)
        );
        assert_eq!(
            action(INFO, InputContext::Playback),
            Some(Action::ToggleInfo)
        );
    }

    #[test]
    fn context_menu_keys_open_the_menu() {
        assert_eq!(
            action(TV_MEDIA_CONTEXT_MENU, InputContext::Browse),
            Some(Action::ContextMenu)
        );
    }

    #[test]
    fn other_keys_are_left_to_slint() {
        assert_eq!(key_text(4), None); // Back
        assert_eq!(key_text(19), None); // D-pad up
    }
}
