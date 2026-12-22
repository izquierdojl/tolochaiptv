#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use tolocha_core::playback::{FailReason, PauseOutcome, PlaybackStats, Seek, SeekOutcome};
use tolocha_core::tracks::{Track, TrackKind};
use tolocha_ui::controllers::player::{
    ErrorButton, InfoField, Layer, MenuEntry, MenuMessage, PanelButton, Player, PlayerEffect,
    PlayerNotice, ScreenMode, Status, SystemMemory, SystemStats,
};
use tolocha_ui::input::{Action, Direction, InputContext};

#[test]
fn zapping_wraps_within_the_group() {
    let mut p = Player::new(vec![10, 11, 12], 12);
    assert_eq!(p.channel(), 12);
    assert_eq!(
        p.apply(Action::ChannelNext),
        PlayerEffect::Play(10),
        "wraps at the end"
    );
    assert_eq!(
        p.apply(Action::ChannelPrev),
        PlayerEffect::Play(12),
        "wraps at the start"
    );
    assert_eq!(
        p.apply(Action::MoveFocus(Direction::Up)),
        PlayerEffect::Play(11)
    );
    assert_eq!(p.status(), Status::Loading);
    assert!(p.overlay());
}

#[test]
fn a_channel_outside_the_list_zaps_alone() {
    let mut p = Player::new(vec![1, 2], 7);
    assert_eq!(p.apply(Action::ChannelNext), PlayerEffect::Play(7));
}

#[test]
fn overlay_shows_and_hides() {
    let mut p = Player::new(vec![1], 1);
    assert_eq!(p.hide_overlay(), PlayerEffect::Changed);
    assert!(!p.overlay());
    assert_eq!(p.hide_overlay(), PlayerEffect::None);
    assert_eq!(p.apply(Action::ShowOverlay), PlayerEffect::OverlayShown);
    assert!(p.overlay());
    assert_eq!(p.toggle_overlay(), PlayerEffect::Changed);
    assert!(!p.overlay());
}

#[test]
fn digits_jump_by_number() {
    let mut p = Player::new(vec![1, 2, 3], 1);
    assert_eq!(p.apply(Action::DigitInput(4)), PlayerEffect::DigitTyped);
    p.apply(Action::DigitInput(2));
    assert_eq!(p.digits(), "42");
    assert_eq!(p.apply(Action::Activate), PlayerEffect::CommitNumber(42));
    assert_eq!(p.digits(), "");
    assert_eq!(p.not_found_number(42), PlayerEffect::OverlayShown);
    assert_eq!(p.not_found(), Some(42));
    assert_eq!(p.jump(vec![20, 21], 21), PlayerEffect::Play(21));
    assert_eq!(p.not_found(), None);
    assert_eq!(
        p.apply(Action::ChannelNext),
        PlayerEffect::Play(20),
        "zaps in the new group"
    );

    for d in [1, 2, 3, 4, 5, 6] {
        p.apply(Action::DigitInput(d));
    }
    assert_eq!(p.digits(), "12345", "at most five digits");
    assert_eq!(
        p.apply(Action::Back),
        PlayerEffect::Changed,
        "Back clears the digits first"
    );
    assert_eq!(p.apply(Action::Back), PlayerEffect::Back(20));
    assert_eq!(p.commit_digits(), PlayerEffect::Changed, "nothing typed");
}

#[test]
fn error_panel_retry_and_next() {
    let mut p = Player::new(vec![1, 2], 1);
    assert_eq!(p.error_focus(), None);
    assert_eq!(
        p.set_status(Status::Failed(FailReason::Timeout)),
        PlayerEffect::Changed
    );
    assert!(p.error_shown());
    assert_eq!(p.error_focus(), Some(ErrorButton::Retry));
    assert_eq!(p.apply(Action::Activate), PlayerEffect::Retry);
    p.apply(Action::MoveFocus(Direction::Right));
    assert_eq!(p.error_focus(), Some(ErrorButton::Next));
    assert_eq!(p.apply(Action::Activate), PlayerEffect::Play(2));
    assert!(!p.error_shown());
    assert_eq!(p.set_status(Status::Playing), PlayerEffect::Changed);
    assert_eq!(p.set_status(Status::Playing), PlayerEffect::None);
    assert_eq!(
        p.apply(Action::ToggleFavorite),
        PlayerEffect::ToggleFavorite(2)
    );
}

#[test]
fn unsupported_format_only_offers_next() {
    let mut p = Player::new(vec![1, 2], 1);
    p.set_status(Status::Failed(FailReason::UnsupportedFormat));
    assert!(!p.can_retry());
    assert_eq!(p.error_focus(), Some(ErrorButton::Next));
    p.apply(Action::MoveFocus(Direction::Left));
    assert_eq!(
        p.error_focus(),
        Some(ErrorButton::Next),
        "Retry is not offered"
    );
    assert_eq!(p.apply(Action::Activate), PlayerEffect::Play(2));
}

/// Focuses `button` in the open panel with the D-pad and presses it.
fn press(p: &mut Player, button: PanelButton) -> PlayerEffect {
    if p.panel_focus().is_none() {
        p.apply(Action::ShowOverlay);
    }
    let rows = p.panel_rows();
    let row = rows.iter().position(|r| r.contains(&button)).unwrap();
    while p.panel_focus().unwrap().0 < row {
        p.apply(Action::MoveFocus(Direction::Down));
    }
    while p.panel_focus().unwrap().0 > row {
        p.apply(Action::MoveFocus(Direction::Up));
    }
    let column = rows[row].iter().position(|&b| b == button).unwrap();
    while p.panel_focus().unwrap().1 < column {
        p.apply(Action::MoveFocus(Direction::Right));
    }
    while p.panel_focus().unwrap().1 > column {
        p.apply(Action::MoveFocus(Direction::Left));
    }
    p.apply(Action::Activate)
}

#[test]
fn ok_opens_the_panel_with_focus_and_the_pointer_without_it() {
    let mut p = Player::new(vec![1, 2, 3], 2);
    assert!(p.overlay());
    assert_eq!(p.panel_focus(), None, "shown on its own");
    assert_eq!(p.input_context(), InputContext::Playback);
    assert_eq!(p.show_overlay(), PlayerEffect::OverlayShown);
    assert_eq!(p.panel_focus(), None, "shown by the pointer");
    assert_eq!(p.apply(Action::ShowOverlay), PlayerEffect::OverlayShown);
    assert!(p.panel_focus().is_some());
    assert_eq!(p.input_context(), InputContext::Panel);
}

#[test]
fn the_panel_has_two_rows_and_up_down_change_row_only_with_focus() {
    let mut p = Player::new(vec![1, 2, 3], 2);
    let [first, second] = p.panel_rows();
    assert_eq!(first.first(), Some(&PanelButton::Back));
    assert_eq!(first.last(), Some(&PanelButton::Next));
    assert!(second.contains(&PanelButton::Favorite));
    assert!(second.contains(&PanelButton::Keypad));
    assert_eq!(
        p.apply(Action::ChannelPrev),
        PlayerEffect::Play(1),
        "without focus, up zaps"
    );
    p.apply(Action::ShowOverlay);
    assert_eq!(p.panel_focus().unwrap().0, 0);
    assert_eq!(
        p.apply(Action::MoveFocus(Direction::Down)),
        PlayerEffect::OverlayShown
    );
    assert_eq!(p.panel_focus().unwrap().0, 1);
    assert_eq!(p.channel(), 1, "the channel stays");
    p.apply(Action::MoveFocus(Direction::Down));
    assert_eq!(p.panel_focus().unwrap().0, 1, "no third row");
    assert_eq!(
        p.apply(Action::ChannelNext),
        PlayerEffect::Play(2),
        "Channel+ still zaps"
    );
    assert!(p.panel_focus().is_some(), "and the focus stays");
}

#[test]
fn changing_row_goes_to_the_closest_button() {
    let mut p = Player::new(vec![1], 1);
    p.apply(Action::ShowOverlay);
    for _ in 0..20 {
        p.apply(Action::MoveFocus(Direction::Right));
    }
    let [first, second] = p.panel_rows();
    assert_eq!(p.panel_focus(), Some((0, first.len() - 1)));
    p.apply(Action::MoveFocus(Direction::Down));
    // Both rows are centred: the end of the longer one is past the end of the shorter one.
    let expected = if second.len() >= first.len() {
        (first.len() - 1) + (second.len() - first.len()).div_ceil(2)
    } else {
        second.len() - 1
    };
    assert_eq!(p.panel_focus(), Some((1, expected)));
}

#[test]
fn the_panel_buttons_work_with_the_pointer_and_the_dpad() {
    let mut p = Player::new(vec![1, 2, 3], 2);
    assert_eq!(press(&mut p, PanelButton::Next), PlayerEffect::Play(3));
    assert_eq!(press(&mut p, PanelButton::Previous), PlayerEffect::Play(2));
    assert_eq!(
        press(&mut p, PanelButton::Favorite),
        PlayerEffect::ToggleFavorite(2)
    );
    assert_eq!(press(&mut p, PanelButton::Back), PlayerEffect::Back(2));
    let (row, column) = p.panel_focus().unwrap();
    assert_eq!(
        p.press_control(row, column),
        PlayerEffect::Back(2),
        "a click"
    );
}

#[test]
fn back_drops_the_panel_focus_before_leaving() {
    let mut p = Player::new(vec![1], 1);
    p.apply(Action::ShowOverlay);
    assert_eq!(p.apply(Action::Back), PlayerEffect::Changed);
    assert_eq!(p.panel_focus(), None);
    assert!(!p.overlay());
    assert_eq!(p.apply(Action::Back), PlayerEffect::Back(1));

    let mut p = Player::new(vec![1], 1);
    assert_eq!(
        p.apply(Action::Back),
        PlayerEffect::Back(1),
        "a panel without focus does not hold Back"
    );
}

#[test]
fn the_hidden_panel_loses_its_focus() {
    let mut p = Player::new(vec![1], 1);
    p.apply(Action::ShowOverlay);
    assert_eq!(p.hide_overlay(), PlayerEffect::Changed);
    assert_eq!(p.panel_focus(), None);
    assert!(!p.overlay());
    assert_eq!(p.input_context(), InputContext::Playback);
}

#[test]
fn the_error_panel_takes_the_focus_from_the_panel() {
    let mut p = Player::new(vec![1, 2], 1);
    p.apply(Action::ShowOverlay);
    p.set_status(Status::Failed(FailReason::Network));
    assert_eq!(p.layer(), Layer::None);
    assert_eq!(
        p.input_context(),
        InputContext::Panel,
        "arrows move its buttons"
    );
    assert_eq!(
        p.apply(Action::MoveFocus(Direction::Down)),
        PlayerEffect::Play(2)
    );
}

#[test]
fn the_keypad_types_a_number_and_ok_commits_it() {
    let mut p = Player::new(vec![1, 2], 1);
    press(&mut p, PanelButton::Keypad);
    assert_eq!(p.keypad(), Some(0));
    assert_eq!(p.input_context(), InputContext::Panel);
    p.apply(Action::Activate); // "1"
    p.apply(Action::MoveFocus(Direction::Right));
    p.apply(Action::Activate); // "2"
    p.press_key(10); // "0"
    assert_eq!(p.digits(), "120");
    p.press_key(9); // erase
    assert_eq!(
        p.hide_overlay(),
        PlayerEffect::None,
        "the keypad stays open"
    );
    assert_eq!(p.press_key(11), PlayerEffect::CommitNumber(12));
    assert_eq!(p.keypad(), None);
}

#[test]
fn back_closes_the_keypad_first() {
    let mut p = Player::new(vec![1, 2], 1);
    press(&mut p, PanelButton::Keypad);
    p.apply(Action::Activate);
    assert_eq!(p.apply(Action::Back), PlayerEffect::OverlayShown);
    assert_eq!((p.keypad(), p.digits()), (None, ""));
    assert!(p.panel_focus().is_some(), "back on the panel");
    assert_eq!(p.apply(Action::Back), PlayerEffect::Changed);
    assert_eq!(p.apply(Action::Back), PlayerEffect::Back(1));
}

// --- Side list (specification 003, US1) ---

fn with_side_list(channel: u32) -> Player {
    let mut p = Player::new(vec![1, 2, 3], channel);
    assert_eq!(p.apply(Action::ToggleSideList), PlayerEffect::OpenSideList);
    p
}

#[test]
fn c_and_close_toggle_the_side_list() {
    let mut p = with_side_list(1);
    assert_eq!(p.layer(), Layer::SideList);
    assert_eq!(p.input_context(), InputContext::SideList);
    assert!(!p.overlay(), "the panel closes");
    assert_eq!(p.apply(Action::ToggleSideList), PlayerEffect::CloseSideList);
    assert_eq!(p.layer(), Layer::None);
    p.apply(Action::ToggleSideList);
    assert_eq!(p.close_side_list(), PlayerEffect::CloseSideList);
    assert_eq!(p.close_side_list(), PlayerEffect::None);
}

#[test]
fn the_side_list_takes_the_arrows_ok_back_and_favorite() {
    let mut p = with_side_list(1);
    for action in [
        Action::MoveFocus(Direction::Up),
        Action::MoveFocus(Direction::Down),
        Action::MoveFocus(Direction::Left),
        Action::Activate,
        Action::Back,
        Action::ToggleFavorite,
        Action::ContextMenu,
    ] {
        assert_eq!(p.apply(action), PlayerEffect::Side(action));
    }
    assert_eq!(p.channel(), 1, "nothing zapped");
}

#[test]
fn channel_keys_and_digits_still_change_channel_with_the_side_list() {
    let mut p = with_side_list(1);
    assert_eq!(p.apply(Action::ChannelNext), PlayerEffect::Play(2));
    assert_eq!(p.apply(Action::ChannelPrev), PlayerEffect::Play(1));
    assert_eq!(p.layer(), Layer::SideList);
    assert!(!p.overlay());
    assert_eq!(p.apply(Action::DigitInput(7)), PlayerEffect::DigitTyped);
    assert_eq!(p.apply(Action::Activate), PlayerEffect::CommitNumber(7));
}

#[test]
fn a_channel_chosen_in_the_side_list_zaps_within_its_folder() {
    let mut p = with_side_list(1);
    assert_eq!(p.jump(vec![20, 21], 21), PlayerEffect::Play(21));
    assert_eq!(p.layer(), Layer::SideList);
    assert_eq!(p.apply(Action::ChannelNext), PlayerEffect::Play(20));
}

#[test]
fn the_pointer_and_the_timer_leave_the_side_list_alone() {
    let mut p = with_side_list(1);
    assert_eq!(p.show_overlay(), PlayerEffect::None);
    assert_eq!(p.toggle_overlay(), PlayerEffect::None);
    p.hide_overlay();
    assert_eq!(p.layer(), Layer::SideList);
}

#[test]
fn the_side_list_opens_from_an_error_and_keeps_the_focus() {
    let mut p = Player::new(vec![1, 2], 1);
    p.set_status(Status::Failed(FailReason::Network));
    assert_eq!(p.apply(Action::ToggleSideList), PlayerEffect::OpenSideList);
    p.set_status(Status::Loading);
    p.set_status(Status::Failed(FailReason::Timeout));
    assert_eq!(p.layer(), Layer::SideList);
    assert_eq!(
        p.apply(Action::Activate),
        PlayerEffect::Side(Action::Activate)
    );
}

#[test]
fn the_panel_has_a_channels_button() {
    let mut p = Player::new(vec![1], 1);
    assert!(p.panel_rows()[1].contains(&PanelButton::Channels));
    assert_eq!(
        press(&mut p, PanelButton::Channels),
        PlayerEffect::OpenSideList
    );
}

// --- Mute and full screen (specification 003, US2) ---

#[test]
fn sound_starts_on_and_m_toggles_it() {
    let mut p = Player::new(vec![1, 2], 1);
    assert!(!p.muted());
    assert_eq!(p.notice(), None);
    assert_eq!(p.apply(Action::ToggleMute), PlayerEffect::SetMuted(true));
    assert!(p.muted());
    assert_eq!(p.notice(), Some(PlayerNotice::Muted));
    assert!(p.take_new_notice());
    assert!(!p.take_new_notice());
    assert_eq!(p.apply(Action::ToggleMute), PlayerEffect::SetMuted(false));
    assert_eq!(p.notice(), None);
}

#[test]
fn the_panel_mutes_too_and_shows_the_indicator() {
    let mut p = Player::new(vec![1], 1);
    assert_eq!(
        press(&mut p, PanelButton::Mute),
        PlayerEffect::SetMuted(true)
    );
    p.dismiss_notice();
    assert!(p.overlay() && p.muted_shown(), "indicator with the panel");
    p.hide_overlay();
    assert!(!p.muted_shown());
}

#[test]
fn changing_channel_while_muted_says_so_again() {
    let mut p = Player::new(vec![1, 2], 1);
    p.set_muted(true);
    assert_eq!(p.notice(), Some(PlayerNotice::Muted), "on entering");
    p.dismiss_notice();
    p.take_new_notice();
    assert_eq!(p.apply(Action::ChannelNext), PlayerEffect::Play(2));
    assert_eq!(p.notice(), Some(PlayerNotice::Muted));
    assert!(p.take_new_notice());
}

#[test]
fn the_full_screen_button_is_for_desktop_only() {
    let mut p = Player::new(vec![1], 1);
    assert_eq!(
        press(&mut p, PanelButton::Fullscreen),
        PlayerEffect::ToggleFullscreen
    );
    p.set_fullscreen_button(false);
    assert!(!p.panel_rows()[1].contains(&PanelButton::Fullscreen));
}

// --- Pause and jumps (specification 003, US3) ---

fn playing() -> Player {
    let mut p = Player::new(vec![1, 2], 1);
    p.set_status(Status::Playing);
    p.hide_overlay();
    p
}

#[test]
fn left_right_and_space_ask_for_jumps_and_pause() {
    let mut p = playing();
    assert_eq!(p.apply(Action::SeekBack), PlayerEffect::Seek(Seek::Back));
    assert_eq!(
        p.apply(Action::SeekForward),
        PlayerEffect::Seek(Seek::Forward)
    );
    assert_eq!(p.apply(Action::TogglePause), PlayerEffect::TogglePause);
    assert_eq!(
        press(&mut p, PanelButton::SeekBack),
        PlayerEffect::Seek(Seek::Back)
    );
    assert_eq!(press(&mut p, PanelButton::Pause), PlayerEffect::TogglePause);
}

#[test]
fn each_jump_says_how_far_behind_live_it_is() {
    let mut p = playing();
    p.sought(SeekOutcome::Moved(Duration::from_secs(10)));
    assert_eq!(p.notice(), Some(PlayerNotice::Behind(10)));
    assert!(p.take_new_notice());
    p.sought(SeekOutcome::Limit(Duration::from_secs(48)));
    assert_eq!(p.notice(), Some(PlayerNotice::Limit(48)));
    p.sought(SeekOutcome::Unavailable);
    assert_eq!(p.notice(), Some(PlayerNotice::Unavailable));
}

#[test]
fn a_pause_is_shown_and_keeps_the_panel() {
    let mut p = playing();
    p.apply(Action::ShowOverlay);
    p.pause_changed(PauseOutcome::Paused);
    assert!(p.paused());
    p.hide_overlay();
    assert!(p.overlay(), "no auto-hide while paused");
    p.pause_changed(PauseOutcome::Resumed(Duration::from_secs(3)));
    assert!(!p.paused());
    p.hide_overlay();
    assert!(!p.overlay());
}

#[test]
fn a_full_buffer_says_why_it_goes_on() {
    let mut p = playing();
    p.pause_changed(PauseOutcome::Paused);
    p.resumed_by_full_buffer();
    assert!(!p.paused());
    assert_eq!(p.notice(), Some(PlayerNotice::Resumed));
}

#[test]
fn another_channel_is_not_paused() {
    let mut p = playing();
    p.pause_changed(PauseOutcome::Paused);
    p.apply(Action::ChannelNext);
    assert!(!p.paused());
}

#[test]
fn the_panel_takes_the_focus_on_pause() {
    let mut p = playing();
    p.apply(Action::ShowOverlay);
    let (row, column) = p.panel_focus().unwrap();
    assert_eq!(p.panel_rows()[row][column], PanelButton::Pause);
}

// --- Track menus (specification 003, US4 and US5) ---

fn track(id: i64, kind: TrackKind, selected: bool) -> Track {
    Track {
        id,
        kind,
        ordinal: u32::try_from(id).unwrap(),
        language: None,
        title: None,
        selected,
    }
}

fn with_tracks() -> Player {
    let mut p = playing();
    p.set_tracks(vec![
        track(1, TrackKind::Audio, false),
        track(2, TrackKind::Audio, true),
        track(1, TrackKind::Subtitle, false),
        track(2, TrackKind::Subtitle, false),
    ]);
    p
}

fn menu(p: &Player) -> (TrackKind, usize) {
    match p.layer() {
        Layer::TrackMenu { kind, index } => (kind, index),
        other => panic!("no menu: {other:?}"),
    }
}

#[test]
fn a_opens_the_audio_menu_on_the_active_track_and_closes_it() {
    let mut p = with_tracks();
    p.apply(Action::OpenAudioMenu);
    assert_eq!(menu(&p), (TrackKind::Audio, 1));
    assert_eq!(p.input_context(), InputContext::TrackMenu);
    assert!(!p.overlay());
    assert_eq!(
        p.menu_entries(),
        [
            MenuEntry::Track {
                id: 1,
                ordinal: 1,
                selected: false
            },
            MenuEntry::Track {
                id: 2,
                ordinal: 2,
                selected: true
            },
        ]
    );
    assert_eq!(p.menu_message(), None);
    p.apply(Action::OpenAudioMenu);
    assert_eq!(p.layer(), Layer::None);
}

#[test]
fn choosing_a_track_closes_the_menu() {
    let mut p = with_tracks();
    p.apply(Action::OpenAudioMenu);
    p.apply(Action::MoveFocus(Direction::Up));
    assert_eq!(p.apply(Action::Activate), PlayerEffect::SelectAudio(1));
    assert_eq!(p.layer(), Layer::None);
}

#[test]
fn the_subtitle_menu_starts_with_off() {
    let mut p = with_tracks();
    p.apply(Action::OpenSubtitleMenu);
    assert_eq!(menu(&p), (TrackKind::Subtitle, 0));
    assert_eq!(p.menu_entries()[0], MenuEntry::Off { selected: true });
    assert_eq!(
        p.apply(Action::Activate),
        PlayerEffect::SelectSubtitles(None)
    );
    p.apply(Action::OpenSubtitleMenu);
    for _ in 0..5 {
        p.apply(Action::MoveFocus(Direction::Down));
    }
    assert_eq!(menu(&p).1, 2, "stops at the end");
    assert_eq!(
        p.apply(Action::Activate),
        PlayerEffect::SelectSubtitles(Some(2))
    );
}

#[test]
fn a_menu_says_when_there_is_nothing_to_choose() {
    let mut p = playing();
    p.set_tracks(vec![track(1, TrackKind::Audio, true)]);
    p.apply(Action::OpenAudioMenu);
    assert_eq!(p.menu_message(), Some(MenuMessage::SingleAudio));
    p.apply(Action::OpenSubtitleMenu);
    assert_eq!(p.menu_message(), Some(MenuMessage::NoSubtitles));
    assert!(p.menu_entries().is_empty());
    p.set_tracks(Vec::new());
    p.apply(Action::OpenAudioMenu);
    assert_eq!(p.menu_message(), Some(MenuMessage::NoAudio));
}

#[test]
fn channel_keys_close_the_menu_and_zap() {
    let mut p = with_tracks();
    p.apply(Action::OpenAudioMenu);
    assert_eq!(p.apply(Action::ChannelNext), PlayerEffect::Play(2));
    assert_eq!(p.layer(), Layer::None);
    p.apply(Action::OpenAudioMenu);
    assert_eq!(
        p.menu_message(),
        Some(MenuMessage::Unavailable),
        "the tracks of the old channel are gone"
    );
}

#[test]
fn back_the_video_and_the_buttons_close_or_open_the_menu() {
    let mut p = with_tracks();
    assert_eq!(press(&mut p, PanelButton::Subtitles), PlayerEffect::Changed);
    assert_eq!(menu(&p).0, TrackKind::Subtitle);
    assert_eq!(p.apply(Action::Back), PlayerEffect::Changed);
    assert_eq!(p.layer(), Layer::None);
    press(&mut p, PanelButton::Audio);
    p.toggle_overlay();
    assert_eq!(p.layer(), Layer::None, "a click on the video closes it");
}

#[test]
fn a_menu_replaces_the_side_list() {
    let mut p = with_side_list(1);
    assert_eq!(p.apply(Action::OpenAudioMenu), PlayerEffect::CloseSideList);
    assert!(matches!(p.layer(), Layer::TrackMenu { .. }));
    assert_eq!(p.apply(Action::ToggleSideList), PlayerEffect::OpenSideList);
    assert_eq!(p.layer(), Layer::SideList);
}

// --- Stream information (specification 003, US6) ---

#[test]
fn info_is_independent_of_the_layers_and_of_back() {
    let mut p = playing();
    assert!(!p.info_visible());
    assert_eq!(p.apply(Action::ToggleInfo), PlayerEffect::SetStats(true));
    assert_eq!(p.layer(), Layer::None);
    assert_eq!(
        p.apply(Action::Back),
        PlayerEffect::Back(1),
        "not closed by Back"
    );
    p.apply(Action::ToggleSideList);
    assert!(p.info_visible());
    p.apply(Action::ToggleSideList);
    p.apply(Action::ChannelNext);
    assert!(p.info_visible(), "kept on channel change");
    assert_eq!(
        press(&mut p, PanelButton::Info),
        PlayerEffect::SetStats(false)
    );
    assert!(!p.info_visible());
}

#[test]
fn every_datum_has_a_row_and_missing_ones_stay_empty() {
    let mut p = playing();
    p.apply(Action::ToggleInfo);
    let empty = p.info_rows();
    let fields: Vec<_> = empty.iter().map(|r| r.0).collect();
    assert_eq!(
        fields,
        [
            InfoField::Resolution,
            InfoField::FrameRate,
            InfoField::VideoFormat,
            InfoField::Decoding,
            InfoField::AudioFormat,
            InfoField::AudioChannels,
            InfoField::AudioLanguage,
            InfoField::ReceiveRate,
            InfoField::Behind,
            InfoField::Buffered,
            InfoField::Dropped,
            InfoField::Screen,
            InfoField::Processor,
            InfoField::Memory,
        ]
    );
    assert!(empty.iter().all(|r| r.1.is_none()), "{empty:?}");

    p.set_stats_data(
        PlaybackStats {
            width: Some(1920),
            height: Some(1080),
            fps_milli: Some(29_970),
            video_codec: Some("h264".into()),
            hardware: Some(true),
            audio_codec: Some("aac".into()),
            audio_channels: Some(2),
            audio_language: Some("spa".into()),
            bytes_per_second: Some(978_000),
            ahead_ms: Some(12_400),
            dropped_frames: 3,
        },
        Duration::from_secs(5),
    );
    p.set_system_data(SystemStats {
        screen: Some(ScreenMode {
            width: 3840,
            height: 2160,
            refresh_millihertz: Some(59_940),
        }),
        processor_percent: Some(12),
        memory: Some(SystemMemory {
            used: 6 << 30,
            total: 31 << 29,
        }),
    });
    let values: Vec<_> = p.info_rows().into_iter().map(|r| r.1.unwrap()).collect();
    assert_eq!(
        values,
        [
            "1920×1080",
            "29.97",
            "h264",
            "hardware",
            "aac",
            "2",
            "spa",
            "7.8 Mbit/s",
            "5 s",
            "12 s",
            "3",
            "3840×2160 · 59.94 Hz",
            "12 %",
            "6.0 / 15.5 GiB",
        ]
    );
    p.apply(Action::ChannelNext);
    assert!(
        p.info_rows()[..11].iter().all(|r| r.1.is_none()),
        "of the old channel"
    );
    assert!(
        p.info_rows()[11..].iter().all(|r| r.1.is_some()),
        "the device is the same"
    );
}
