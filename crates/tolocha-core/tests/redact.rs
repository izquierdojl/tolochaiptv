//! T015 — SecretUrl / RedactedUrl (FR-045, contracts/core-services.md `redact`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::redact::{RedactedUrl, SecretUrl, has_credentials};

#[test]
fn debug_never_reveals_the_url() {
    let url = SecretUrl::new("http://user:pass@host.tv/get.php?username=u&password=p");
    assert_eq!(format!("{url:?}"), "SecretUrl(****)");
}

#[test]
fn expose_returns_the_full_url() {
    let raw = "http://user:pass@host.tv/list.m3u";
    assert_eq!(SecretUrl::new(raw).expose(), raw);
}

#[test]
fn detects_userinfo() {
    assert!(has_credentials("http://user:pass@host.tv/list.m3u"));
    assert!(has_credentials("https://token@host.tv/list.m3u"));
}

#[test]
fn detects_credential_query_keys_case_insensitively() {
    for key in [
        "username", "password", "token", "key", "auth", "PASSWORD", "Token",
    ] {
        let url = format!("http://host.tv/get.php?type=m3u&{key}=secret");
        assert!(has_credentials(&url), "{key} should be detected");
    }
}

#[test]
fn detects_xtream_paths() {
    assert!(has_credentials(
        "http://host.tv:8080/live/juan/s3cr3t/1234.ts"
    ));
    assert!(has_credentials("http://host.tv/movie/juan/s3cr3t/99.mkv"));
    assert!(has_credentials("http://host.tv/series/juan/s3cr3t/7.mp4"));
}

#[test]
fn plain_urls_have_no_credentials() {
    assert!(!has_credentials(
        "https://iptv-org.example/countries/es.m3u"
    ));
    assert!(!has_credentials("http://host.tv/live/channel.m3u8"));
    assert!(!has_credentials("http://host.tv/list.m3u?type=m3u_plus"));
}

#[test]
fn redaction_keeps_only_scheme_host_and_last_segment() {
    let red = RedactedUrl::from_raw("http://user:pass@host.tv:8080/live/juan/s3cr3t/1234.ts");
    assert_eq!(red.to_string(), "http://host.tv:8080/…/1234.ts");
}

#[test]
fn redaction_masks_queries_and_drops_fragments() {
    let red = RedactedUrl::from_raw("http://host.tv/get.php?username=juan&password=s3cr3t#frag");
    assert_eq!(red.to_string(), "http://host.tv/…/get.php?****");
}

#[test]
fn redaction_of_root_and_short_paths() {
    assert_eq!(
        RedactedUrl::from_raw("http://host.tv").to_string(),
        "http://host.tv"
    );
    assert_eq!(
        RedactedUrl::from_raw("http://host.tv/").to_string(),
        "http://host.tv/"
    );
    assert_eq!(
        RedactedUrl::from_raw("http://host.tv/a.m3u").to_string(),
        "http://host.tv/…/a.m3u"
    );
}

#[test]
fn redacted_output_never_contains_secrets() {
    let cases = [
        "http://juan:s3cr3t@host.tv/list.m3u",
        "http://host.tv/get.php?username=juan&password=s3cr3t",
        "http://host.tv/live/juan/s3cr3t/1.ts",
        "rtmp://juan:s3cr3t@host.tv/app/stream",
    ];
    for raw in cases {
        let shown = SecretUrl::new(raw).redacted().to_string();
        assert!(
            !shown.contains("juan") && !shown.contains("s3cr3t"),
            "{raw} -> {shown}"
        );
    }
}

#[test]
fn malformed_input_is_fully_masked() {
    for raw in ["", "not a url", "juan:s3cr3t", "://", "http://", "http://@"] {
        let shown = RedactedUrl::from_raw(raw).to_string();
        assert!(
            !shown.contains("s3cr3t") && !shown.contains("juan"),
            "{raw:?} -> {shown}"
        );
    }
}
