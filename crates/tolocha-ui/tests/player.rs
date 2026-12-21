#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::playback::FailReason;
use tolocha_ui::controllers::player::{ErrorButton, Player, PlayerEffect, Status};
use tolocha_ui::input::{Action, Direction};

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

#[test]
fn overlay_buttons_work_with_left_right_and_ok() {
    let mut p = Player::new(vec![1, 2, 3], 2);
    // Right goes to "next channel", the last button.
    p.apply(Action::MoveFocus(Direction::Right));
    assert_eq!(p.control(), Some(4));
    assert_eq!(p.apply(Action::ShowOverlay), PlayerEffect::Play(3));
    p.apply(Action::MoveFocus(Direction::Left));
    assert_eq!(p.control(), Some(3));
    p.apply(Action::MoveFocus(Direction::Left));
    assert_eq!(
        p.apply(Action::ShowOverlay),
        PlayerEffect::ToggleFavorite(3)
    );
    p.apply(Action::MoveFocus(Direction::Left));
    assert_eq!(p.apply(Action::ShowOverlay), PlayerEffect::Play(2));
    p.apply(Action::MoveFocus(Direction::Left));
    assert_eq!(p.apply(Action::ShowOverlay), PlayerEffect::Back(2));
    p.hide_overlay();
    assert_eq!(p.control(), None);
}

#[test]
fn the_keypad_types_a_number_and_ok_commits_it() {
    let mut p = Player::new(vec![1, 2], 1);
    p.press_control(3);
    assert_eq!(p.keypad(), Some(0));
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
    p.press_control(3);
    p.apply(Action::Activate);
    assert_eq!(p.apply(Action::Back), PlayerEffect::OverlayShown);
    assert_eq!((p.keypad(), p.digits()), (None, ""));
    assert_eq!(p.apply(Action::Back), PlayerEffect::Back(1));
}
