//! T043 — property tests for the M3U parser.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use tolocha_core::m3u::{M3uParser, parse};

fn line() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("#EXTM3U".to_owned()),
        "#EXTINF:-?[0-9]{0,2}( [a-z-]{1,10}=(\"[^\"\n\r]{0,12}\"?|[^ \n\r]{0,8}))*,[^\n\r]{0,16}",
        "#EXTVLCOPT:http-(user-agent|referrer)=[^\n\r]{0,10}",
        "#EXTGRP:[^\n\r]{0,10}",
        "(http|https|rtmp|udp)://[a-z]{1,8}/[^\n\r]{0,16}",
        "[^\n\r]{0,20}",
        Just(String::new()),
    ]
}

fn playlist() -> impl Strategy<Value = Vec<u8>> {
    (
        prop::collection::vec(line(), 0..40),
        prop::sample::select(vec!["\n", "\r\n", "\r"]),
    )
        .prop_map(|(lines, eol)| lines.join(eol).into_bytes())
}

fn chunked(
    bytes: &[u8],
    cuts: &[usize],
) -> Result<tolocha_core::snapshot::PlaylistSnapshot, tolocha_core::model::LoadError> {
    let mut p = M3uParser::new();
    let mut start = 0;
    for &cut in cuts {
        let end = start + cut.min(bytes.len() - start);
        p.feed(&bytes[start..end]);
        start = end;
    }
    p.feed(&bytes[start..]);
    p.finish()
}

proptest! {
    #[test]
    fn never_panics_on_any_bytes(bytes in prop::collection::vec(any::<u8>(), 0..2048)) {
        let _ = parse(&bytes);
    }

    #[test]
    fn never_panics_on_playlist_like_input(bytes in playlist()) {
        if let Ok(s) = parse(&bytes) {
            prop_assert!(!s.channels.is_empty());
            for (i, c) in s.channels.iter().enumerate() {
                prop_assert_eq!(c.index as usize, i);
                prop_assert!((c.group as usize) < s.groups.len());
                prop_assert!(!c.name.trim().is_empty());
            }
            prop_assert_eq!(s.by_key.len(), s.channels.len(), "keys are unique");
        }
    }

    #[test]
    fn chunking_invariance(bytes in playlist(), cuts in prop::collection::vec(0usize..64, 0..16)) {
        prop_assert_eq!(chunked(&bytes, &cuts), parse(&bytes));
    }
}
