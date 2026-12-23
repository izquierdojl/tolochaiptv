//! Incremental, tolerant M3U/M3U8 parser (contracts/m3u-grammar.md).
//!
//! The parser never fails on a single entry and never panics on any byte sequence; it only
//! rejects a whole playlist (`NotM3u`, `Empty`). Feed it chunks as they are downloaded.

use std::borrow::Cow;

use crate::model::{LoadError, StreamProtocol};
use crate::snapshot::PlaylistSnapshot;

/// Longer lines are truncated and their entry is skipped.
pub const MAX_LINE_BYTES: usize = 64 * 1024;
/// Bytes inspected to tell playlists from HTML pages or binaries.
const SNIFF_BYTES: usize = 4096;
const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

/// A valid entry as read from the playlist, before grouping and identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEntry {
    pub name: String,
    pub url: String,
    /// Empty when the entry has no group.
    pub group: String,
    pub logo: Option<String>,
    pub tvg_id: Option<String>,
    pub chno: Option<u32>,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
}

/// Valid entries in order of appearance plus the number of invalid ones.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedEntries {
    pub entries: Vec<RawEntry>,
    pub skipped: u32,
}

/// Attributes of an `#EXTINF` line.
#[derive(Debug, Default)]
struct ExtInf {
    title: String,
    tvg_id: Option<String>,
    tvg_name: Option<String>,
    logo: Option<String>,
    group: Option<String>,
    chno: Option<u32>,
    user_agent: Option<String>,
    referrer: Option<String>,
}

/// `#EXTVLCOPT` and `#EXTGRP` values seen since the last completed entry.
#[derive(Debug, Default)]
struct Options {
    user_agent: Option<String>,
    referrer: Option<String>,
    extgrp: Option<String>,
}

#[derive(Debug, Default)]
pub struct M3uParser {
    line: Vec<u8>,
    overlong: bool,
    first_line: bool,
    head: Vec<u8>,
    sniffed: bool,
    rejected: Option<LoadError>,
    pending: Option<ExtInf>,
    options: Options,
    out: ParsedEntries,
    seen_extinf: bool,
    seen_stream_inf: bool,
    guide_url: Option<String>,
}

impl M3uParser {
    pub fn new() -> Self {
        Self {
            first_line: true,
            ..Self::default()
        }
    }

    /// The playlist was already rejected; further input is ignored and can stop being read.
    pub fn rejection(&self) -> Option<&LoadError> {
        self.rejected.as_ref()
    }

    pub fn feed(&mut self, mut chunk: &[u8]) {
        if self.rejected.is_some() {
            return;
        }
        if !self.sniffed {
            let take = chunk.len().min(SNIFF_BYTES - self.head.len());
            self.head.extend_from_slice(&chunk[..take]);
            if self.head.len() >= SNIFF_BYTES {
                self.sniff();
                if self.rejected.is_some() {
                    return;
                }
            }
        }
        while let Some(pos) = chunk.iter().position(|&b| b == b'\n' || b == b'\r') {
            self.push(&chunk[..pos]);
            self.end_line();
            chunk = &chunk[pos + 1..];
        }
        self.push(chunk);
    }

    /// The guide the header declares; read it before [`finish`](Self::finish), after the
    /// first lines were fed.
    pub fn guide_url(&self) -> Option<&str> {
        self.guide_url.as_deref()
    }

    /// Parses the end of the input and returns the valid entries.
    pub fn finish_entries(mut self) -> Result<ParsedEntries, LoadError> {
        if !self.line.is_empty() || self.overlong {
            self.end_line();
        }
        if !self.sniffed {
            self.sniff();
        }
        if let Some(err) = self.rejected {
            return Err(err);
        }
        if self.pending.is_some() {
            self.out.skipped += 1;
        }
        if self.seen_stream_inf && !self.seen_extinf {
            return Err(LoadError::NotM3u {
                looks_like_stream: true,
            });
        }
        if self.out.entries.is_empty() {
            return Err(LoadError::Empty);
        }
        Ok(self.out)
    }

    /// Parses the end of the input and builds the snapshot.
    pub fn finish(self) -> Result<PlaylistSnapshot, LoadError> {
        self.finish_entries().map(PlaylistSnapshot::build)
    }

    fn push(&mut self, bytes: &[u8]) {
        if self.overlong {
            return;
        }
        let room = MAX_LINE_BYTES - self.line.len();
        if bytes.len() > room {
            self.line.extend_from_slice(&bytes[..room]);
            self.overlong = true;
        } else {
            self.line.extend_from_slice(bytes);
        }
    }

    fn sniff(&mut self) {
        self.sniffed = true;
        let head = &self.head;
        let has = |needle: &[u8]| {
            head.windows(needle.len())
                .any(|w| w.eq_ignore_ascii_case(needle))
        };
        if has(b"#EXTM3U") || has(b"#EXTINF") {
            return;
        }
        let controls = head
            .iter()
            .filter(|&&b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r'))
            .count();
        let binary = !head.is_empty() && controls * 10 >= head.len();
        if binary || has(b"<html") || has(b"<!doctype") {
            self.rejected = Some(LoadError::NotM3u {
                looks_like_stream: false,
            });
        }
    }

    fn end_line(&mut self) {
        let mut bytes = std::mem::take(&mut self.line);
        let overlong = std::mem::replace(&mut self.overlong, false);
        if std::mem::replace(&mut self.first_line, false) && bytes.starts_with(UTF8_BOM) {
            bytes.drain(..UTF8_BOM.len());
        }
        if overlong {
            self.skip_entry();
        } else {
            let text = decode(&bytes);
            self.process_line(text.trim());
        }
        bytes.clear();
        self.line = bytes; // keep the allocation
    }

    fn skip_entry(&mut self) {
        self.out.skipped += 1;
        self.pending = None;
        self.options = Options::default();
    }

    fn process_line(&mut self, line: &str) {
        if line.is_empty() {
            return;
        }
        if let Some(rest) = strip_prefix_ci(line, "#EXTINF:") {
            if self.pending.is_some() {
                self.skip_entry();
            }
            self.seen_extinf = true;
            self.pending = Some(parse_extinf(rest));
        } else if let Some(rest) = strip_prefix_ci(line, "#EXTVLCOPT:") {
            if let Some((key, value)) = rest.split_once('=') {
                let value = non_empty(value);
                match key.trim().to_ascii_lowercase().as_str() {
                    "http-user-agent" => self.options.user_agent = value,
                    "http-referrer" | "http-referer" => self.options.referrer = value,
                    _ => {}
                }
            }
        } else if let Some(rest) = strip_prefix_ci(line, "#EXTGRP:") {
            self.options.extgrp = non_empty(rest);
        } else if strip_prefix_ci(line, "#EXT-X-STREAM-INF").is_some() {
            self.seen_stream_inf = true;
        } else if let Some(rest) = strip_prefix_ci(line, "#EXTM3U") {
            self.guide_url = self.guide_url.take().or_else(|| declared_guide(rest));
        } else if line.starts_with('#') {
            // Other directives and comments.
        } else if scheme(line).is_some() {
            self.complete_entry(line);
        } else if self.pending.is_some() {
            self.skip_entry();
        }
    }

    fn complete_entry(&mut self, url: &str) {
        let options = std::mem::take(&mut self.options);
        let info = self.pending.take();
        let entry = match info {
            Some(info) => {
                let name = match info.title.trim() {
                    "" => info.tvg_name.unwrap_or_default(),
                    title => title.to_owned(),
                };
                RawEntry {
                    name,
                    url: url.to_owned(),
                    group: info.group.or(options.extgrp).unwrap_or_default(),
                    logo: info.logo,
                    tvg_id: info.tvg_id,
                    chno: info.chno,
                    user_agent: options.user_agent.or(info.user_agent),
                    referrer: options.referrer.or(info.referrer),
                }
            }
            None => RawEntry {
                name: name_from_url(url),
                url: url.to_owned(),
                group: options.extgrp.unwrap_or_default(),
                logo: None,
                tvg_id: None,
                chno: None,
                user_agent: options.user_agent,
                referrer: options.referrer,
            },
        };
        if entry.name.trim().is_empty() {
            self.out.skipped += 1;
        } else {
            self.out.entries.push(entry);
        }
    }
}

/// `x-tvg-url` or `url-tvg` of the header: the first address, only `http` and `https`
/// (contracts/guide-xmltv.md).
fn declared_guide(header: &str) -> Option<String> {
    let lower = header.to_ascii_lowercase();
    let value = ["x-tvg-url=", "url-tvg="].iter().find_map(|key| {
        let at = lower.find(key)? + key.len();
        let rest = &header[at..];
        Some(match rest.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next().unwrap_or_default(),
            None => rest.split_whitespace().next().unwrap_or_default(),
        })
    })?;
    let first = value.split(',').next().unwrap_or_default().trim();
    is_http(first).then(|| first.to_owned())
}

/// Parses a whole playlist held in memory.
pub fn parse(bytes: &[u8]) -> Result<PlaylistSnapshot, LoadError> {
    let mut parser = M3uParser::new();
    parser.feed(bytes);
    parser.finish()
}

/// Protocol from scheme and extension (FR-022a).
pub fn detect_protocol(url: &str) -> StreamProtocol {
    let Some(scheme) = scheme(url) else {
        return StreamProtocol::Unsupported(String::new());
    };
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return StreamProtocol::Unsupported(scheme);
    }
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if path.ends_with(".m3u8") {
        StreamProtocol::Hls
    } else if path.ends_with(".ts") {
        StreamProtocol::MpegTs
    } else {
        StreamProtocol::Http
    }
}

/// The scheme of `scheme://…`, if well formed.
fn scheme(s: &str) -> Option<&str> {
    let (scheme, _) = s.split_once("://")?;
    let mut chars = scheme.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid.then_some(scheme)
}

fn decode(bytes: &[u8]) -> Cow<'_, str> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => {
            encoding_rs::WINDOWS_1252
                .decode_without_bom_handling(bytes)
                .0
        }
    }
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &s[prefix.len()..])
}

fn non_empty(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

fn is_http(url: &str) -> bool {
    strip_prefix_ci(url, "http://").is_some() || strip_prefix_ci(url, "https://").is_some()
}

/// Title for a URL without `#EXTINF`: its last path segment, percent-decoded, or the host.
fn name_from_url(url: &str) -> String {
    let without_query = url.split(['?', '#']).next().unwrap_or_default();
    let after_scheme = without_query
        .split_once("://")
        .map_or(without_query, |(_, rest)| rest);
    let mut segments = after_scheme.split('/');
    let host = segments.next().unwrap_or_default();
    let last = segments.rev().find(|s| !s.is_empty()).unwrap_or(host);
    percent_decode(last)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (
            bytes[i],
            bytes.get(i + 1).copied().and_then(hex),
            bytes.get(i + 2).copied().and_then(hex),
        ) {
            (b'%', Some(hi), Some(lo)) => {
                out.push(u8::try_from(hi * 16 + lo).unwrap_or(b'?'));
                i += 3;
            }
            (b, _, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parses `duration attrs,title` after `#EXTINF:`.
fn parse_extinf(rest: &str) -> ExtInf {
    let mut info = ExtInf::default();
    let mut s = rest.trim_start();
    // Duration: optional sign, digits and decimals; ignored.
    s = s
        .trim_start_matches(['-', '+'])
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    loop {
        s = s.trim_start();
        let Some(c) = s.chars().next() else { break };
        if c == ',' {
            info.title = s[1..].trim().to_owned();
            break;
        }
        // Key: up to '=', whitespace or ','.
        let key_end = s
            .find(|c: char| c == '=' || c == ',' || c.is_whitespace())
            .unwrap_or(s.len());
        let key = &s[..key_end];
        s = &s[key_end..];
        if !s.starts_with('=') {
            continue; // bare word: ignored
        }
        s = &s[1..];
        let value;
        match s.chars().next() {
            Some(q @ ('"' | '\'')) => {
                let body = &s[1..];
                if let Some(end) = body.find(q) {
                    value = &body[..end];
                    s = &body[end + 1..];
                } else {
                    // Unclosed quote: recover up to the next whitespace.
                    let end = body.find(char::is_whitespace).unwrap_or(body.len());
                    value = &body[..end];
                    s = &body[end..];
                }
            }
            _ => {
                let end = s
                    .find(|c: char| c == ',' || c.is_whitespace())
                    .unwrap_or(s.len());
                value = &s[..end];
                s = &s[end..];
            }
        }
        apply_attribute(&mut info, key, value);
    }
    info
}

fn apply_attribute(info: &mut ExtInf, key: &str, value: &str) {
    let value = value.trim();
    let text = || non_empty(value);
    match key.to_ascii_lowercase().as_str() {
        "tvg-id" => info.tvg_id = text(),
        "tvg-name" => info.tvg_name = text(),
        "tvg-logo" | "logo" => info.logo = text().filter(|v| is_http(v)),
        "group-title" => info.group = text(),
        "tvg-chno" | "channel-number" => info.chno = value.parse().ok().filter(|&n: &u32| n > 0),
        "http-user-agent" | "user-agent" => info.user_agent = text(),
        "http-referrer" | "referer" | "referrer" => info.referrer = text(),
        _ => {}
    }
}
