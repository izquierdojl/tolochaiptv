//! Specification 004: telling a film or an episode from a live channel by its address
//! (research.md R-43).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use tolocha_core::redact::SecretUrl;
use tolocha_core::video::looks_like_video;

fn looks(url: &str) -> bool {
    looks_like_video(&SecretUrl::new(url))
}

#[test]
fn a_file_extension_makes_it_a_video() {
    for ext in [
        "mkv", "avi", "mp4", "m4v", "mov", "wmv", "flv", "webm", "mpg", "mpeg", "vob", "ogv",
        "divx", "3gp",
    ] {
        assert!(looks(&format!("http://e.test/a/film.{ext}")), "{ext}");
        assert!(
            looks(&format!("http://e.test/film.{}", ext.to_uppercase())),
            "{ext}"
        );
    }
    assert!(
        looks("http://e.test/film.mkv?token=abc"),
        "the query does not count"
    );
    assert!(looks("https://e.test/film.mp4#t=10"));
}

#[test]
fn the_movie_and_series_routes_make_it_a_video() {
    assert!(looks("http://e.test/movie/user/pass/123"));
    assert!(looks("http://e.test:8080/series/user/pass/456"));
    assert!(looks("http://user:pw@e.test/movie/1"));
}

#[test]
fn live_addresses_are_not_videos() {
    for url in [
        "http://e.test/live/user/pass/1",
        "http://e.test/1.ts",
        "http://e.test/index.m3u8",
        "http://e.test/channel",
        "http://e.test/",
        "http://e.test",
        "http://movie.test/1",
        "http://e.test/x/movie/1",
        "http://e.test/film.mkv/live",
        "http://e.test/play?file=a.mkv",
        "",
        "mkv",
    ] {
        assert!(!looks(url), "{url}");
    }
}

proptest! {
    #[test]
    fn no_address_makes_it_panic(url in "\\PC{0,200}") {
        let _ = looks(&url);
    }

    #[test]
    fn nor_any_bytes_after_a_scheme(rest in proptest::collection::vec(any::<u8>(), 0..100)) {
        let _ = looks(&format!("http://{}", String::from_utf8_lossy(&rest)));
    }
}
