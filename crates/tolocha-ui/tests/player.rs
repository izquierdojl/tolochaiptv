#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use tolocha_core::playback::{FailReason, PauseOutcome, PlaybackStats, Seek, SeekOutcome};
use tolocha_core::tracks::{Track, TrackKind};
use tolocha_core::video::Direction as Jump;
use tolocha_ui::controllers::player::{
    COUNTDOWN_SECONDS, EndOption, ErrorButton, InfoField, Layer, MenuEntry, MenuMessage,
    OfferButton, PanelButton, Player, PlayerEffect, PlayerNotice, ScreenMode, Status, SystemMemory,
    SystemStats, VideoState,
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
fn with_a_guide_information_is_the_programme_and_then_the_stream() {
    let mut p = playing();
    p.set_schedule_button(true);
    assert_eq!(p.apply(Action::ToggleInfo), PlayerEffect::ShowProgramme);
    assert!(!p.info_visible());
    assert_eq!(
        press(&mut p, PanelButton::Info),
        PlayerEffect::ShowProgramme
    );
    // From the data of the programme, or without any.
    assert_eq!(p.show_technical(), PlayerEffect::SetStats(true));
    assert_eq!(p.show_technical(), PlayerEffect::None);
    assert_eq!(p.apply(Action::ToggleInfo), PlayerEffect::SetStats(false));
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

// Specification 004, user story 1: a video on screen.

fn state(pending: bool) -> VideoState {
    VideoState {
        duration_ms: 3_600_000,
        shown_ms: 600_000,
        loaded: (590_000, 640_000),
        pending,
    }
}

fn video() -> Player {
    let mut p = Player::new(vec![1, 2, 3], 2);
    p.set_status(Status::Playing);
    p.set_video(Some(state(false)));
    p.hide_overlay();
    p
}

fn button_at(p: &Player) -> PanelButton {
    let (row, column) = p.panel_focus().expect("panel focused");
    p.panel_rows()[row][column]
}

#[test]
fn up_and_down_open_the_bar_without_changing_entry() {
    for direction in [Direction::Up, Direction::Down] {
        let mut p = video();
        assert_eq!(p.input_context(), InputContext::Video);
        assert_eq!(
            p.apply(Action::MoveFocus(direction)),
            PlayerEffect::OverlayShown
        );
        assert_eq!(p.layer(), Layer::Bar);
        assert_eq!(p.input_context(), InputContext::Bar);
        assert!(p.overlay());
        assert_eq!(p.channel(), 2);
    }
    let mut p = video();
    assert_eq!(p.apply(Action::ChannelNext), PlayerEffect::Play(3));
    assert_eq!(p.video(), None, "the next entry is not known yet");
    assert_eq!(p.input_context(), InputContext::Playback);
}

#[test]
fn the_wheel_does_nothing_on_a_video() {
    let mut p = video();
    assert_eq!(p.wheel(true), PlayerEffect::None);
    assert_eq!(p.channel(), 2);
    let mut live = Player::new(vec![1, 2, 3], 2);
    assert_eq!(live.wheel(true), PlayerEffect::Play(3));
    assert_eq!(live.wheel(false), PlayerEffect::Play(2));
}

#[test]
fn ok_opens_the_panel_on_pause_and_the_bar_is_above_it() {
    let mut p = video();
    p.apply(Action::ShowOverlay);
    assert_eq!(button_at(&p), PanelButton::Pause);
    p.apply(Action::MoveFocus(Direction::Up));
    assert_eq!(p.layer(), Layer::Bar);
    p.apply(Action::MoveFocus(Direction::Up));
    assert_eq!(p.layer(), Layer::Bar, "nothing above");
    p.apply(Action::MoveFocus(Direction::Down));
    assert_eq!(button_at(&p), PanelButton::Pause);
}

#[test]
fn the_arrows_move_the_video() {
    let step = |direction, on_bar| PlayerEffect::Step { direction, on_bar };
    let mut p = video();
    assert_eq!(p.apply(Action::SeekBack), step(Jump::Back, false));
    assert_eq!(p.apply(Action::SeekForward), step(Jump::Forward, false));
    p.apply(Action::MoveFocus(Direction::Down));
    assert_eq!(p.apply(Action::SeekForward), step(Jump::Forward, true));
    assert_eq!(p.apply(Action::Activate), PlayerEffect::Commit);
    assert_eq!(p.apply(Action::Restart), PlayerEffect::SeekTo(0));
    assert_eq!(p.apply(Action::TogglePause), PlayerEffect::TogglePause);
    assert_eq!(p.layer(), Layer::Bar);
}

#[test]
fn back_cancels_the_mark_before_closing() {
    let mut p = video();
    p.apply(Action::MoveFocus(Direction::Down));
    p.set_video(Some(state(true)));
    assert_eq!(p.hide_overlay(), PlayerEffect::None, "not while marking");
    assert_eq!(p.apply(Action::Back), PlayerEffect::CancelSeek);
    assert_eq!(p.layer(), Layer::Bar);
    p.set_video(Some(state(false)));
    assert_eq!(p.apply(Action::Back), PlayerEffect::Changed);
    assert_eq!(p.layer(), Layer::None);
    assert!(!p.overlay());
}

#[test]
fn hiding_the_panel_leaves_the_bar() {
    let mut p = video();
    p.apply(Action::MoveFocus(Direction::Down));
    assert_eq!(p.hide_overlay(), PlayerEffect::Changed);
    assert_eq!(p.layer(), Layer::None);
}

#[test]
fn the_jump_buttons_move_ten_seconds() {
    let mut p = video();
    p.apply(Action::ShowOverlay);
    let row = p.panel_rows()[0].clone();
    let at = |b| row.iter().position(|&x| x == b).unwrap();
    assert_eq!(
        p.press_control(0, at(PanelButton::SeekBack)),
        PlayerEffect::Jump(Jump::Back)
    );
    assert_eq!(
        p.press_control(0, at(PanelButton::SeekForward)),
        PlayerEffect::Jump(Jump::Forward)
    );
}

#[test]
fn a_jump_shows_where_it_went() {
    let mut p = video();
    p.jumped();
    assert_eq!(
        p.notice(),
        Some(PlayerNotice::Position {
            position_ms: 600_000,
            duration_ms: 3_600_000
        })
    );
    p.pause_changed(PauseOutcome::Paused);
    p.dismiss_notice();
    p.pause_changed(PauseOutcome::Resumed(Duration::ZERO));
    assert_eq!(p.notice(), None, "there is no live to be behind");
}

#[test]
fn choosing_audio_in_a_video_keeps_the_pause() {
    let mut p = video();
    p.set_tracks(vec![
        track(1, TrackKind::Audio, true),
        track(2, TrackKind::Audio, false),
    ]);
    p.pause_changed(PauseOutcome::Paused);
    p.toggle_menu(TrackKind::Audio);
    p.choose(1);
    assert!(p.paused());
}

#[test]
fn nothing_of_this_on_a_live_channel() {
    let mut p = Player::new(vec![1, 2, 3], 2);
    p.set_status(Status::Playing);
    assert_eq!(p.apply(Action::SeekBack), PlayerEffect::Seek(Seek::Back));
    assert_eq!(p.apply(Action::Restart), PlayerEffect::None);
    p.apply(Action::ShowOverlay);
    p.apply(Action::MoveFocus(Direction::Up));
    assert!(matches!(p.layer(), Layer::Panel { row: 0, .. }));
    p.apply(Action::Back);
    assert_eq!(
        p.apply(Action::MoveFocus(Direction::Up)),
        PlayerEffect::Play(1)
    );
}

#[test]
fn times_are_written_as_a_clock() {
    use tolocha_ui::present::clock_time;
    assert_eq!(clock_time(0), "0:00");
    assert_eq!(clock_time(245_900), "4:05");
    assert_eq!(clock_time(3_723_000), "1:02:03");
    assert_eq!(clock_time(-5), "0:00");
}

// Specification 004, user story 2 (FR-017).

#[test]
fn going_on_and_not_being_able_to_are_said() {
    let mut p = video();
    p.resumed_from(245_000);
    assert_eq!(
        p.notice(),
        Some(PlayerNotice::ContinuesAt {
            position_ms: 245_000
        })
    );
    assert!(p.take_new_notice());
    p.cannot_resume();
    assert_eq!(p.notice(), Some(PlayerNotice::CannotResume));
}

#[test]
fn a_video_has_a_button_to_start_over() {
    let mut p = video();
    p.apply(Action::ShowOverlay);
    let row = p.panel_rows()[0].clone();
    let at = |b| row.iter().position(|&x| x == b);
    let restart = at(PanelButton::Restart).expect("on a video");
    assert_eq!(restart, at(PanelButton::SeekForward).unwrap() + 1);
    assert_eq!(p.press_control(0, restart), PlayerEffect::SeekTo(0));

    let live = Player::new(vec![1], 1);
    assert!(!live.panel_rows()[0].contains(&PanelButton::Restart));
}

// Specification 004, user story 4: the end of a video.

use EndOption as E;

/// The second of three videos has just ended.
fn ended() -> Player {
    let mut p = video();
    let next = p.following();
    assert_eq!(next, Some(3));
    assert_eq!(p.ended(next), PlayerEffect::Changed);
    p
}

fn right() -> Action {
    Action::MoveFocus(Direction::Right)
}

/// Lets the countdown run out; what it asked for.
fn run_out(p: &mut Player) -> PlayerEffect {
    for _ in 1..COUNTDOWN_SECONDS {
        assert_eq!(p.tick_countdown(), PlayerEffect::Changed);
    }
    p.tick_countdown()
}

#[test]
fn the_end_offers_the_next_one_with_a_countdown() {
    let p = ended();
    assert_eq!(p.end_options(), [E::Next, E::Cancel, E::SeeAgain, E::Back]);
    assert_eq!(p.end_focus(), Some(0));
    assert_eq!(p.countdown(), Some(COUNTDOWN_SECONDS));
    assert_eq!(COUNTDOWN_SECONDS, 10);
    assert_eq!(p.input_context(), InputContext::End);
    assert!(!p.overlay());
}

#[test]
fn the_countdown_plays_the_next_one() {
    let mut p = ended();
    assert_eq!(run_out(&mut p), PlayerEffect::Play(3));
    assert_eq!(p.countdown(), None);
    assert_eq!(p.end_focus(), None);
    assert!(p.end_options().is_empty());
    assert_eq!(p.status(), Status::Loading);
    assert_eq!(p.tick_countdown(), PlayerEffect::None);
}

#[test]
fn next_can_be_chosen_at_once() {
    let mut p = ended();
    assert_eq!(p.apply(Action::Activate), PlayerEffect::Play(3));
    assert_eq!(p.countdown(), None);
}

#[test]
fn cancelling_keeps_the_other_options() {
    let mut p = ended();
    p.apply(right());
    assert_eq!(p.apply(Action::Activate), PlayerEffect::Changed);
    assert_eq!(p.countdown(), None);
    assert_eq!(p.end_options(), [E::Next, E::SeeAgain, E::Back]);
    assert_eq!(p.end_focus(), Some(0));
    assert_eq!(p.tick_countdown(), PlayerEffect::None);
    assert_eq!(p.input_context(), InputContext::End);
}

#[test]
fn see_again_and_back() {
    let mut p = ended();
    p.apply(right());
    p.apply(right());
    assert_eq!(p.apply(Action::Activate), PlayerEffect::SeeAgain);
    assert_eq!(p.channel(), 2);
    assert_eq!(p.status(), Status::Loading);
    assert_eq!(p.countdown(), None);

    let mut p = ended();
    assert_eq!(p.apply(Action::Restart), PlayerEffect::SeeAgain);

    let mut p = ended();
    assert_eq!(p.apply(Action::Back), PlayerEffect::Back(2));

    let mut p = ended();
    assert_eq!(p.choose_end(3), PlayerEffect::Back(2));
}

#[test]
fn without_a_next_video_nothing_is_counted() {
    let mut p = video();
    assert_eq!(p.ended(None), PlayerEffect::Changed);
    assert_eq!(p.end_options(), [E::SeeAgain, E::Back]);
    assert_eq!(p.end_focus(), Some(0));
    assert_eq!(p.countdown(), None);
}

#[test]
fn the_last_of_the_list_has_no_following_one() {
    let p = Player::new(vec![1, 2, 3], 3);
    assert_eq!(p.following(), None);
}

#[test]
fn an_end_is_taken_once() {
    let mut p = ended();
    p.tick_countdown();
    assert_eq!(p.ended(Some(3)), PlayerEffect::None);
    assert_eq!(p.countdown(), Some(COUNTDOWN_SECONDS - 1));
}

#[test]
fn after_three_in_a_row_it_waits() {
    let mut p = Player::new((1..=6).collect(), 1);
    for expected in 2..=4 {
        p.set_status(Status::Playing);
        p.ended(p.following());
        assert_eq!(run_out(&mut p), PlayerEffect::Play(expected));
    }
    p.set_status(Status::Playing);
    p.ended(p.following());
    assert_eq!(p.countdown(), None);
    assert_eq!(p.end_options(), [E::Next, E::SeeAgain, E::Back]);
}

#[test]
fn any_action_or_pointer_movement_starts_the_count_over() {
    for touch in [true, false] {
        let mut p = Player::new((1..=6).collect(), 1);
        for _ in 0..3 {
            p.set_status(Status::Playing);
            p.ended(p.following());
            run_out(&mut p);
        }
        p.set_status(Status::Playing);
        if touch {
            p.show_overlay();
        } else {
            p.apply(Action::ToggleMute);
        }
        p.ended(p.following());
        assert_eq!(p.countdown(), Some(COUNTDOWN_SECONDS), "touch: {touch}");
    }
}

#[test]
fn the_list_and_the_background_cancel_the_countdown() {
    let mut p = ended();
    assert_eq!(p.apply(Action::ToggleSideList), PlayerEffect::OpenSideList);
    assert_eq!(p.countdown(), None);
    // Closing the list goes back to the options: the video is over.
    assert_eq!(p.close_side_list(), PlayerEffect::CloseSideList);
    assert_eq!(p.input_context(), InputContext::End);
    assert_eq!(p.end_options(), [E::Next, E::SeeAgain, E::Back]);

    let mut p = ended();
    assert_eq!(p.cancel_countdown(), PlayerEffect::Changed);
    assert_eq!(p.countdown(), None);
    assert_eq!(p.cancel_countdown(), PlayerEffect::None);
}

#[test]
fn changing_entry_leaves_the_end() {
    let mut p = ended();
    assert_eq!(p.apply(Action::ChannelPrev), PlayerEffect::Play(1));
    assert_eq!(p.countdown(), None);
    assert!(p.end_options().is_empty());
}

#[test]
fn the_end_ignores_the_wheel_and_the_video_keys() {
    let mut p = ended();
    p.set_video(None);
    assert_eq!(p.wheel(true), PlayerEffect::None);
    assert_eq!(p.show_overlay(), PlayerEffect::None);
    assert_eq!(p.toggle_overlay(), PlayerEffect::None);
    assert!(!p.overlay());
    assert_eq!(p.countdown(), Some(COUNTDOWN_SECONDS));
}

#[test]
fn a_video_ending_under_the_list_waits() {
    let mut p = video();
    p.apply(Action::ToggleSideList);
    p.ended(p.following());
    assert_eq!(p.countdown(), None);
    assert_eq!(p.input_context(), InputContext::SideList);
    p.close_side_list();
    assert_eq!(p.input_context(), InputContext::End);
}

// Specification 005, user story 9: a video left halfway that takes long to open.

fn opening(resumable: bool) -> Player {
    let mut p = Player::new(vec![1, 2], 1);
    p.set_resumable(resumable);
    p
}

#[test]
fn a_slow_opening_offers_a_way_out() {
    let mut p = opening(true);
    assert!(p.offer().is_empty(), "not from the first moment");
    assert_eq!(p.set_slow(), PlayerEffect::Changed);
    assert_eq!(p.offer(), [OfferButton::StartOver, OfferButton::Back]);

    // With the D-pad alone.
    assert_eq!(p.input_context(), InputContext::Playback);
    p.apply(Action::ShowOverlay);
    assert_eq!(p.offer_focus(), Some(0));
    p.apply(Action::MoveFocus(Direction::Right));
    assert_eq!(p.offer_focus(), Some(1));
    assert_eq!(p.apply(Action::Activate), PlayerEffect::Back(1));
    p.apply(Action::MoveFocus(Direction::Left));
    assert_eq!(p.apply(Action::Activate), PlayerEffect::StartOver);
    assert_eq!(p.layer(), Layer::None);

    // With nothing saved there is no other place to start from.
    let mut p = opening(false);
    p.set_slow();
    assert_eq!(p.offer(), [OfferButton::Back]);
    assert_eq!(p.apply(Action::Restart), PlayerEffect::None);
}

#[test]
fn the_offer_goes_away_with_what_it_was_about() {
    let mut p = opening(true);
    p.set_slow();
    p.apply(Action::ShowOverlay);
    p.set_status(Status::Playing);
    assert!(p.offer().is_empty());
    assert_eq!(p.layer(), Layer::None);
    assert_eq!(p.set_slow(), PlayerEffect::None, "it plays already");
}

#[test]
fn going_on_halfway_offers_the_start() {
    let mut p = opening(true);
    p.resumed_from(245_000);
    p.set_status(Status::Playing);
    p.set_video(Some(state(false)));
    assert_eq!(p.offer(), [OfferButton::StartOver]);
    // One press only reaches the button; the notice waits for the answer.
    assert_eq!(p.apply(Action::ShowOverlay), PlayerEffect::Changed);
    assert_eq!(p.dismiss_notice(), PlayerEffect::None);
    assert_eq!(p.apply(Action::Activate), PlayerEffect::StartOver);
    assert!(p.offer().is_empty());

    // Declined, and with the pointer.
    p.resumed_from(245_000);
    p.apply(Action::ShowOverlay);
    assert_eq!(p.apply(Action::Back), PlayerEffect::Changed);
    assert!(p.offer().is_empty());
    p.resumed_from(245_000);
    assert_eq!(p.choose_offer(0), PlayerEffect::StartOver);
}

#[test]
fn a_video_that_did_not_open_can_start_over() {
    let mut p = opening(true);
    p.set_status(Status::Failed(FailReason::Timeout));
    assert_eq!(p.error_focus(), Some(ErrorButton::Retry));
    p.apply(Action::MoveFocus(Direction::Right));
    assert_eq!(p.error_focus(), Some(ErrorButton::StartOver));
    assert_eq!(p.apply(Action::Activate), PlayerEffect::StartOver);
    p.apply(Action::MoveFocus(Direction::Right));
    assert_eq!(p.error_focus(), Some(ErrorButton::Next));

    // Where it cannot continue, retrying starts over already.
    let mut p = opening(true);
    p.set_status(Status::Failed(FailReason::CannotContinue));
    assert_eq!(p.error_buttons(), [ErrorButton::Retry, ErrorButton::Next]);
}
