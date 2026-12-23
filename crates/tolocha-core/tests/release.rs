//! Specification 005, block C: what is read from the published release (research.md R-53,
//! data-model.md).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use tolocha_core::model::Timestamp;
use tolocha_core::ports::{CancelToken, FetchError};
use tolocha_core::release::{
    CheckError, CheckResult, DownloadError, Release, ReleaseError, Version, check, download,
    parse_latest, releases_url,
};
use tolocha_core::testing::{FakeFetcher, FakeResponse};

const REPO: &str = "https://github.com/izquierdojl/tolochaiptv";
const HASH: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn json(tag: &str, page: &str, assets: &str, extra: &str) -> Vec<u8> {
    format!(
        r###"{{"tag_name":"{tag}","published_at":"2026-12-30T10:00:00Z","html_url":"{page}",
        "body":"## Novedades\r\n\r\n- **Guía** ([más](https://x.example))\r\n- `Acerca de`\r\n\r\n---\r\nLicencias",
        "assets":[{assets}]{extra}}}"###
    )
    .into_bytes()
}

fn apk(url: &str, digest: &str) -> String {
    format!(
        r#"{{"name":"a.deb","size":1,"browser_download_url":"{REPO}/releases/download/v1/a.deb"}},
        {{"name":"TolochaIPTV.apk","size":42,"digest":{digest},"browser_download_url":"{url}"}}"#
    )
}

fn page() -> String {
    format!("{REPO}/releases/tag/v0.5.0")
}

fn release(tag: &str) -> Release {
    let url = format!("{REPO}/releases/download/{tag}/TolochaIPTV.apk");
    let asset = apk(&url, &format!("\"sha256:{HASH}\""));
    parse_latest(&json(tag, &page(), &asset, "")).unwrap()
}

#[test]
fn versions_are_read_with_and_without_v_and_compared_by_number() {
    let v = |s: &str| s.parse::<Version>().ok();
    let five = v("v0.5.0").unwrap();
    assert_eq!((five.major, five.minor, five.patch), (0, 5, 0));
    assert_eq!(v("0.5.0"), Some(five));
    assert_eq!(five.to_string(), "0.5.0");
    assert!(v("0.10.0") > v("0.9.9"));
    assert!(v("1.0.0") > v("0.99.99"));
    for bad in [
        "0.5",
        "0.5.0-rc1",
        "v0.5.0+1",
        "a.b.c",
        "",
        "0.5.0.1",
        "-1.0.0",
    ] {
        assert_eq!(v(bad), None, "{bad}");
    }
}

#[test]
fn the_release_is_read() {
    let release = release("v0.5.0");
    assert_eq!(release.version, "0.5.0".parse().unwrap());
    assert_eq!(release.published_at, "2026-12-30T10:00:00Z");
    assert_eq!(release.page_url, page());
    let apk = release.apk.unwrap();
    assert_eq!(apk.size, 42);
    assert_eq!(apk.sha256.as_deref(), Some(HASH));
    assert!(apk.url.ends_with("/TolochaIPTV.apk"));
}

#[test]
fn notes_are_plain_text_without_the_licences() {
    let notes = release("v0.5.0").notes;
    assert_eq!(notes, "Novedades\n\n• Guía (más)\n• Acerca de");
}

#[test]
fn drafts_previews_and_suffixes_are_not_offered() {
    for extra in [r#","draft":true"#, r#","prerelease":true"#] {
        assert_eq!(
            parse_latest(&json("v0.5.0", &page(), "", extra)),
            Err(ReleaseError::NotOffered)
        );
    }
    assert_eq!(
        parse_latest(&json("v0.5.0-rc1", &page(), "", "")),
        Err(ReleaseError::NotOffered)
    );
    assert_eq!(parse_latest(b"{"), Err(ReleaseError::Malformed));
    assert_eq!(parse_latest(b"{}"), Err(ReleaseError::Malformed));
}

#[test]
fn addresses_outside_the_project_are_refused() {
    for foreign in [
        "https://github.com/someone/tolochaiptv/releases",
        "https://github.com/izquierdojl/tolochaiptv.evil/releases",
        "http://github.com/izquierdojl/tolochaiptv/releases",
    ] {
        assert_eq!(
            parse_latest(&json("v0.5.0", foreign, "", "")),
            Err(ReleaseError::ForeignAddress),
            "{foreign}"
        );
    }
    let asset = apk("https://evil.example/a.apk", "null");
    let release = parse_latest(&json("v0.5.0", &page(), &asset, "")).unwrap();
    assert_eq!(release.apk, None);
}

#[test]
fn a_release_without_apk_or_digest() {
    assert_eq!(
        parse_latest(&json("v0.5.0", &page(), "", "")).unwrap().apk,
        None
    );
    let url = format!("{REPO}/releases/download/v0.5.0/TolochaIPTV.apk");
    for digest in ["null", "\"md5:abc\"", "\"sha256:zz\""] {
        let asset = apk(&url, digest);
        let release = parse_latest(&json("v0.5.0", &page(), &asset, "")).unwrap();
        assert_eq!(release.apk.unwrap().sha256, None, "{digest}");
    }
}

#[test]
fn checking_compares_with_the_running_version_in_one_request() {
    let ask = |response: FakeResponse, current: &str| {
        let fetcher = FakeFetcher::new();
        fetcher.respond(releases_url(), response);
        let result = check(&fetcher, current.parse().unwrap());
        assert_eq!(fetcher.calls(), 1, "no retries");
        let request = &fetcher.requests()[0];
        assert_eq!(request.user_agent, None);
        assert_eq!(request.referrer, None);
        result
    };
    let body = || FakeResponse::body(json("v0.5.0", &page(), "", ""));
    assert!(matches!(ask(body(), "0.4.0"), CheckResult::Newer(r) if r.version.minor == 5));
    assert_eq!(ask(body(), "0.5.0"), CheckResult::UpToDate);
    assert_eq!(ask(body(), "0.6.0"), CheckResult::UpToDate);
    assert_eq!(
        ask(FakeResponse::Error(FetchError::Unreachable), "0.4.0"),
        CheckResult::Failed(CheckError::Offline)
    );
    assert_eq!(
        ask(FakeResponse::Error(FetchError::Timeout), "0.4.0"),
        CheckResult::Failed(CheckError::Timeout)
    );
    assert_eq!(
        ask(FakeResponse::Error(FetchError::HttpStatus(403)), "0.4.0"),
        CheckResult::Failed(CheckError::Refused)
    );
    assert_eq!(
        ask(FakeResponse::body("nonsense"), "0.4.0"),
        CheckResult::Failed(CheckError::BadAnswer)
    );
    assert_eq!(tolocha_core::release::CHECK_LIMIT.as_secs(), 10);
    let _ = Timestamp::from_millis(0);
}

#[test]
fn the_apk_is_downloaded_whole_or_not_at_all() {
    let dir = std::env::temp_dir().join(format!("tolocha-release-{}", std::process::id()));
    let dest = dir.join("updates").join("update.apk");
    let mut apk = release("v0.5.0").apk.unwrap();
    let fetcher = FakeFetcher::new();
    fetcher.respond(&apk.url, FakeResponse::body(vec![7u8; 42]));
    let mut seen = Vec::new();
    download(&fetcher, &apk, &dest, &CancelToken::new(), &mut |n| {
        seen.push(n);
    })
    .unwrap();
    assert_eq!(std::fs::read(&dest).unwrap().len(), 42);
    assert_eq!(seen.last(), Some(&42));

    for size in [41, 43] {
        apk.size = size;
        assert_eq!(
            download(&fetcher, &apk, &dest, &CancelToken::new(), &mut |_| {}),
            Err(DownloadError::Incomplete)
        );
        assert!(!dest.exists(), "nothing is left");
    }
    apk.size = 42;
    let cancel = CancelToken::new();
    cancel.cancel();
    assert_eq!(
        download(&fetcher, &apk, &dest, &cancel, &mut |_| {}),
        Err(DownloadError::Cancelled)
    );
    assert!(!dest.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

proptest! {
    #[test]
    fn no_answer_panics(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        let _ = parse_latest(&bytes);
    }

    #[test]
    fn no_notes_panic(body in "\\PC{0,200}|[\\[\\]()*_`#>\\- \n]{0,80}") {
        let body = serde_json::to_string(&body).unwrap();
        let page = page();
        let json = format!(
            r#"{{"tag_name":"v1.0.0","html_url":"{page}","published_at":"","body":{body},"assets":[]}}"#
        );
        prop_assert!(parse_latest(json.as_bytes()).is_ok());
    }
}

#[test]
fn an_automatic_check_is_due_once_a_day_and_only_if_asked_for() {
    use tolocha_core::release::check_due;
    let at = |hours: i64| Timestamp::from_millis(hours * 3_600_000);
    assert!(!check_due(false, None, at(100)));
    assert!(check_due(true, None, at(100)));
    assert!(!check_due(true, Some(at(100)), at(123)));
    assert!(check_due(true, Some(at(100)), at(124)));
    // A clock that went back does not stop the checks for ever.
    assert!(check_due(true, Some(at(200)), at(100)));
}
