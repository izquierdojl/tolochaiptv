//! T042 — incremental parsing and the 64 KiB line limit.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
use common::*;
use tolocha_core::m3u::{M3uParser, MAX_LINE_BYTES, parse};

fn parse_in_chunks(bytes: &[u8], size: usize) -> tolocha_core::snapshot::PlaylistSnapshot {
    let mut p = M3uParser::new();
    for chunk in bytes.chunks(size) {
        p.feed(chunk);
    }
    p.finish().unwrap()
}

#[test]
fn any_chunk_size_gives_the_same_result() {
    for name in [
        "basic.m3u",
        "bom_crlf.m3u",
        "mixed_encoding.m3u",
        "extvlcopt.m3u",
        "real_sample_anon.m3u",
    ] {
        let bytes = fixture(name);
        let whole = parse(&bytes).unwrap();
        for size in [1, 2, 3, 7, 64, 1000] {
            assert_eq!(
                parse_in_chunks(&bytes, size),
                whole,
                "{name} in chunks of {size}"
            );
        }
    }
}

#[test]
fn overlong_line_skips_its_entry_only() {
    let mut bytes = b"#EXTM3U\n#EXTINF:-1,Largo\nhttp://x/".to_vec();
    bytes.extend(std::iter::repeat_n(b'a', MAX_LINE_BYTES + 10));
    bytes.extend_from_slice(b"\n#EXTINF:-1,Corto\nhttp://x/short\n");
    let s = parse_in_chunks(&bytes, 4096);
    assert_eq!(counts(&s), (1, 1, 0));
    assert_eq!(names(&s), ["Corto"]);
}

#[test]
fn line_of_exactly_the_limit_is_kept() {
    let mut url = b"http://x/".to_vec();
    url.resize(MAX_LINE_BYTES, b'b');
    let mut bytes = b"#EXTINF:-1,Justo\n".to_vec();
    bytes.extend_from_slice(&url);
    bytes.push(b'\n');
    assert_eq!(counts(&parse(&bytes).unwrap()), (1, 0, 0));
}

#[test]
fn last_line_without_newline_is_parsed() {
    let s = parse(b"#EXTINF:-1,Final\nhttp://x/final").unwrap();
    assert_eq!(names(&s), ["Final"]);
}
