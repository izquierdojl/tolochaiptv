//! URL secrecy (FR-045, constitution VII).
//!
//! [`SecretUrl`] holds a full URL that may carry credentials. It deliberately does **not**
//! implement `Display`, and its `Debug` never prints the URL, so it cannot leak into logs or
//! error messages by accident. [`RedactedUrl`] is the only form meant for screens and logs.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Query keys whose presence marks a URL as carrying credentials (compared case-insensitively).
const CREDENTIAL_QUERY_KEYS: &[&str] = &[
    "username",
    "user",
    "password",
    "pass",
    "pwd",
    "token",
    "access_token",
    "key",
    "apikey",
    "api_key",
    "auth",
];

/// First path segments of Xtream-style URLs: `/<kind>/<user>/<password>/<id>`.
const XTREAM_PATH_KINDS: &[&str] = &["live", "movie", "series", "timeshift"];

/// A URL that may contain credentials. Never displayed or logged in full.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SecretUrl(String);

impl SecretUrl {
    /// Wraps a raw URL. No validation is done: malformed URLs are kept as-is and redact to `****`.
    pub fn new(raw: impl Into<String>) -> Self {
        Self(raw.into())
    }

    /// The full URL, for the network layer and the player only.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// The form that may be shown on screen or written to logs.
    pub fn redacted(&self) -> RedactedUrl {
        RedactedUrl::from_raw(&self.0)
    }

    /// Whether the URL carries credentials (see [`has_credentials`]).
    pub fn has_credentials(&self) -> bool {
        has_credentials(&self.0)
    }
}

impl fmt::Debug for SecretUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretUrl(****)")
    }
}

/// A URL reduced to scheme, host, port and (when it looks like a file name) the last path
/// segment. Query strings are replaced by `?****`; user info and fragments are dropped.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RedactedUrl(String);

impl RedactedUrl {
    /// Redacts a raw URL. Anything that cannot be parsed is shown as `****`.
    pub fn from_raw(raw: &str) -> Self {
        Self(redact(raw).unwrap_or_else(|| "****".to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RedactedUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for RedactedUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RedactedUrl({})", self.0)
    }
}

/// Parts of a URL, borrowed from the input. Only what redaction and detection need.
struct UrlParts<'a> {
    scheme: &'a str,
    userinfo: Option<&'a str>,
    host_port: &'a str,
    path: &'a str,
    query: Option<&'a str>,
}

fn split_url(raw: &str) -> Option<UrlParts<'_>> {
    let (scheme, rest) = raw.split_once("://")?;
    let scheme_ok = !scheme.is_empty()
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    if !scheme_ok {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, remainder) = rest.split_at(authority_end);
    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((info, host)) => (Some(info), host),
        None => (None, authority),
    };
    if host_port.is_empty() {
        return None;
    }
    let without_fragment = remainder
        .split_once('#')
        .map_or(remainder, |(before, _)| before);
    let (path, query) = match without_fragment.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (without_fragment, None),
    };
    Some(UrlParts {
        scheme,
        userinfo,
        host_port,
        path,
        query,
    })
}

fn redact(raw: &str) -> Option<String> {
    let parts = split_url(raw)?;
    let mut out = format!("{}://{}", parts.scheme, parts.host_port);
    match parts.path {
        "" => {}
        "/" => out.push('/'),
        path => {
            let last = path
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or_default();
            // Only show the last segment when it looks like a file name (`list.m3u`, `1.ts`):
            // bare segments may themselves be user names or passwords.
            if last.contains('.') {
                out.push_str("/…/");
                out.push_str(last);
            } else {
                out.push_str("/…/****");
            }
        }
    }
    if parts.query.is_some_and(|q| !q.is_empty()) {
        out.push_str("?****");
    }
    Some(out)
}

/// Whether a URL carries credentials: user info, a credential-like query key, or an
/// Xtream-style path (`/live/<user>/<password>/<id>`).
pub fn has_credentials(raw: &str) -> bool {
    let Some(parts) = split_url(raw) else {
        return false;
    };
    if parts.userinfo.is_some_and(|info| !info.is_empty()) {
        return true;
    }
    let query_has_key = parts.query.is_some_and(|query| {
        query.split('&').any(|pair| {
            let key = pair.split_once('=').map_or(pair, |(key, _)| key);
            CREDENTIAL_QUERY_KEYS
                .iter()
                .any(|k| k.eq_ignore_ascii_case(key))
        })
    });
    if query_has_key {
        return true;
    }
    let segments: Vec<&str> = parts.path.split('/').filter(|s| !s.is_empty()).collect();
    segments.len() >= 4
        && segments.first().is_some_and(|kind| {
            XTREAM_PATH_KINDS
                .iter()
                .any(|k| k.eq_ignore_ascii_case(kind))
        })
}
