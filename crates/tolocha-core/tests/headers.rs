//! T067 — header resolution: channel > playlist > app default (FR-022b; data-model.md
//! Channel.user_agent, Channel.referrer, Playlist.user_agent, Playlist.referrer).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::playback::{Headers, resolve_headers};

fn channel(list: &str) -> tolocha_core::model::Channel {
    let s = tolocha_core::m3u::parse(list.as_bytes()).unwrap();
    s.channels[0].clone()
}

const APP_UA: &str = "TolochaIPTV/0.0.0";

#[test]
fn channel_values_win() {
    let ch = channel(
        "#EXTM3U\n#EXTINF:-1 http-user-agent=\"ChanUA\" http-referrer=\"https://c/\",X\nhttp://e/x\n",
    );
    let playlist = Headers {
        user_agent: Some("ListUA".into()),
        referrer: Some("https://l/".into()),
    };
    let h = resolve_headers(&ch, &playlist, APP_UA);
    assert_eq!(h.user_agent.as_deref(), Some("ChanUA"));
    assert_eq!(h.referrer.as_deref(), Some("https://c/"));
}

#[test]
fn playlist_values_fill_the_gaps() {
    let ch = channel("#EXTM3U\n#EXTINF:-1,X\nhttp://e/x\n");
    let playlist = Headers {
        user_agent: Some("ListUA".into()),
        referrer: Some("https://l/".into()),
    };
    let h = resolve_headers(&ch, &playlist, APP_UA);
    assert_eq!(h.user_agent.as_deref(), Some("ListUA"));
    assert_eq!(h.referrer.as_deref(), Some("https://l/"));
}

#[test]
fn app_default_user_agent_and_no_referrer() {
    let ch = channel("#EXTM3U\n#EXTINF:-1,X\nhttp://e/x\n");
    let h = resolve_headers(&ch, &Headers::default(), APP_UA);
    assert_eq!(h.user_agent.as_deref(), Some(APP_UA));
    assert_eq!(h.referrer, None);
}

#[test]
fn extvlcopt_values_count_as_channel_values() {
    let ch = channel(
        "#EXTM3U\n#EXTINF:-1,X\n#EXTVLCOPT:http-user-agent=VlcUA\n#EXTVLCOPT:http-referrer=https://v/\nhttp://e/x\n",
    );
    let h = resolve_headers(&ch, &Headers::default(), APP_UA);
    assert_eq!(h.user_agent.as_deref(), Some("VlcUA"));
    assert_eq!(h.referrer.as_deref(), Some("https://v/"));
}
