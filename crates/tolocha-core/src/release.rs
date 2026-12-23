//! The published release of the application and how to fetch it (specification 005, block C;
//! research.md R-53 and R-54).

use std::fmt;
use std::io::{Read, Write};
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use crate::model::Timestamp;
use crate::ports::{CancelToken, FetchError, FetchRequest, Fetcher};
use crate::redact::SecretUrl;

/// Addresses of a release are only taken from here (data-model.md).
pub const PROJECT_URL: &str = "https://github.com/izquierdojl/tolochaiptv";

const LATEST_URL: &str = "https://api.github.com/repos/izquierdojl/tolochaiptv/releases/latest";

/// Longest a check may take (SC-011).
pub const CHECK_LIMIT: Duration = Duration::from_secs(10);

/// An answer larger than this is not a release.
const MAX_ANSWER: u64 = 1024 * 1024;

/// Where the latest release is asked for. Only a build for rehearsals changes it.
pub fn releases_url() -> &'static str {
    option_env!("TOLOCHA_RELEASES_URL").unwrap_or(LATEST_URL)
}

/// `major.minor.patch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    /// The version this build was made from.
    pub fn current() -> Self {
        env!("CARGO_PKG_VERSION").parse().unwrap_or(Self {
            major: 0,
            minor: 0,
            patch: 0,
        })
    }
}

/// Not three numbers: a suffix such as `-rc1` is never offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a version number")]
pub struct VersionError;

impl FromStr for Version {
    type Err = VersionError;

    fn from_str(text: &str) -> Result<Self, VersionError> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let mut parts = text.split('.').map(|part| {
            let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            digits
                .then(|| part.parse().ok())
                .flatten()
                .ok_or(VersionError)
        });
        let mut next = || parts.next().ok_or(VersionError)?;
        let version = Self {
            major: next()?,
            minor: next()?,
            patch: next()?,
        };
        match parts.next() {
            None => Ok(version),
            Some(_) => Err(VersionError),
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// The Android package of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Apk {
    pub url: String,
    pub size: u64,
    /// SHA-256 as 64 lowercase hexadecimal digits.
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// As published, ISO 8601.
    pub published_at: String,
    pub page_url: String,
    /// Plain text.
    pub notes: String,
    pub apk: Option<Apk>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReleaseError {
    #[error("the answer is not a release")]
    Malformed,
    #[error("the release is a draft or a preview")]
    NotOffered,
    #[error("the release points outside the project")]
    ForeignAddress,
}

/// Why a check could not tell anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckError {
    Offline,
    Timeout,
    /// The service said no (for instance, too many requests).
    Refused,
    BadAnswer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckResult {
    Newer(Release),
    UpToDate,
    Failed(CheckError),
}

/// Whether an address belongs to the project (or, in a rehearsal build, to its server).
fn trusted(url: &str) -> bool {
    let under = |base: &str| {
        url.strip_prefix(base)
            .is_some_and(|rest| rest.starts_with('/'))
    };
    under(PROJECT_URL)
        || option_env!("TOLOCHA_RELEASES_URL").is_some_and(|test| under(origin(test)))
}

/// `http://host:port` of an address.
fn origin(url: &str) -> &str {
    let host = url.find("://").map_or(0, |i| i + 3);
    url[host..]
        .find('/')
        .map_or(url, |path| &url[..host + path])
}

/// Reads the answer of the "latest release" service.
pub fn parse_latest(bytes: &[u8]) -> Result<Release, ReleaseError> {
    use serde_json::Value;

    let json: Value = serde_json::from_slice(bytes).map_err(|_| ReleaseError::Malformed)?;
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    let flag = |key: &str| json.get(key).and_then(Value::as_bool) == Some(true);
    let tag = text(&json, "tag_name").ok_or(ReleaseError::Malformed)?;
    let page_url = text(&json, "html_url").ok_or(ReleaseError::Malformed)?;
    if flag("draft") || flag("prerelease") {
        return Err(ReleaseError::NotOffered);
    }
    let version = tag.parse().map_err(|_| ReleaseError::NotOffered)?;
    if !trusted(&page_url) {
        return Err(ReleaseError::ForeignAddress);
    }
    let apk = json
        .get("assets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|a| text(a, "name").is_some_and(|n| n.ends_with(".apk")))
        .find_map(|asset| {
            let url = text(asset, "browser_download_url").filter(|u| trusted(u))?;
            let size = asset.get("size")?.as_u64()?;
            let sha256 = text(asset, "digest")
                .and_then(|d| d.strip_prefix("sha256:").map(str::to_ascii_lowercase))
                .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()));
            Some(Apk { url, size, sha256 })
        });
    Ok(Release {
        version,
        published_at: text(&json, "published_at").unwrap_or_default(),
        page_url,
        notes: plain_text(&text(&json, "body").unwrap_or_default()),
        apk,
    })
}

/// Markdown as plain text, up to the `---` line that starts the licence notes.
fn plain_text(markdown: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in markdown.lines() {
        let line = line.trim_end();
        let body = line.trim_start();
        if body == "---" {
            break;
        }
        let body = body.trim_start_matches(['#', '>']).trim_start();
        let (bullet, body) = match body.strip_prefix("- ").or_else(|| body.strip_prefix("* ")) {
            Some(rest) => ("• ", rest),
            None => ("", body),
        };
        let line = format!("{bullet}{}", inline_text(body));
        // One empty line at most between paragraphs, none at the start.
        if line.is_empty() && lines.last().is_none_or(String::is_empty) {
            continue;
        }
        lines.push(line);
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.join("\n")
}

/// Drops emphasis and code marks, and keeps only the words of a link.
fn inline_text(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find("](") {
        let (before, after) = rest.split_at(at);
        let Some(end) = after.find(')') else { break };
        match before.rfind('[') {
            Some(open) => {
                out.push_str(&before[..open]);
                out.push_str(&before[open + 1..]);
            }
            None => out.push_str(&rest[..at + end + 1]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out.replace("**", "").replace("__", "").replace('`', "")
}

/// Whether an automatic check is due: only if the user turned it on, once a day (FR-038).
pub fn check_due(enabled: bool, last: Option<Timestamp>, now: Timestamp) -> bool {
    const DAY: u64 = 24 * 60 * 60 * 1000;
    enabled && last.is_none_or(|last| now.as_millis().abs_diff(last.as_millis()) >= DAY)
}

/// Asks once for the latest release and compares it with `current`. The fetcher sets the time
/// limit ([`CHECK_LIMIT`]) and must not retry.
pub fn check(fetcher: &dyn Fetcher, current: Version) -> CheckResult {
    match fetch_latest(fetcher) {
        Ok(release) if release.version > current => CheckResult::Newer(release),
        Ok(_) => CheckResult::UpToDate,
        Err(err) => CheckResult::Failed(err),
    }
}

fn request(url: &str) -> FetchRequest {
    FetchRequest {
        url: SecretUrl::new(url),
        user_agent: None,
        referrer: None,
    }
}

fn fetch_latest(fetcher: &dyn Fetcher) -> Result<Release, CheckError> {
    let mut bytes = Vec::new();
    fetcher
        .open(&request(releases_url()), &CancelToken::new())
        .map_err(|err| match err {
            FetchError::HttpStatus(_) => CheckError::Refused,
            FetchError::Timeout => CheckError::Timeout,
            _ => CheckError::Offline,
        })?
        .take(MAX_ANSWER)
        .read_to_end(&mut bytes)
        .map_err(|_| CheckError::Offline)?;
    parse_latest(&bytes).map_err(|_| CheckError::BadAnswer)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DownloadError {
    #[error("cancelled")]
    Cancelled,
    #[error("the download failed")]
    Network,
    #[error("the file is not the size announced")]
    Incomplete,
    #[error("the file could not be written")]
    Disk,
}

/// Downloads the package to `dest`, telling the bytes received so far. On failure nothing is
/// left behind.
pub fn download(
    fetcher: &dyn Fetcher,
    apk: &Apk,
    dest: &Path,
    cancel: &CancelToken,
    progress: &mut dyn FnMut(u64),
) -> Result<(), DownloadError> {
    let result = write_apk(fetcher, apk, dest, cancel, progress);
    if result.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    result
}

fn write_apk(
    fetcher: &dyn Fetcher,
    apk: &Apk,
    dest: &Path,
    cancel: &CancelToken,
    progress: &mut dyn FnMut(u64),
) -> Result<(), DownloadError> {
    let failed = |cancel: &CancelToken, other| {
        if cancel.is_cancelled() {
            DownloadError::Cancelled
        } else {
            other
        }
    };
    let mut from = fetcher
        .open(&request(&apk.url), cancel)
        .map_err(|_| failed(cancel, DownloadError::Network))?;
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|_| DownloadError::Disk)?;
    }
    let mut to = std::fs::File::create(dest).map_err(|_| DownloadError::Disk)?;
    let mut buffer = vec![0; 64 * 1024];
    let mut done = 0u64;
    loop {
        let read = from
            .read(&mut buffer)
            .map_err(|_| failed(cancel, DownloadError::Network))?;
        if read == 0 {
            break;
        }
        done += read as u64;
        if done > apk.size {
            return Err(DownloadError::Incomplete);
        }
        to.write_all(&buffer[..read])
            .map_err(|_| DownloadError::Disk)?;
        progress(done);
    }
    if done != apk.size {
        return Err(DownloadError::Incomplete);
    }
    to.flush().map_err(|_| DownloadError::Disk)
}
