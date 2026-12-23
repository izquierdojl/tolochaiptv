//! The value each kind of item carries (data-model.md "Elementos"). Unknown fields are
//! ignored and new ones are optional, so that versions understand each other.

use serde::{Deserialize, Serialize};

/// Where a list comes from. A URL travels with its credentials: items only go inside the
/// encrypted channel or an encrypted backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SharedSource {
    Url {
        url: String,
    },
    File {
        name: String,
        /// BLAKE3 of the content, in hexadecimal; empty if it was never read.
        #[serde(default)]
        hash: String,
        #[serde(default)]
        size: u64,
        /// The device that has the original file, in hexadecimal.
        #[serde(default)]
        origin: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListValue {
    pub name: String,
    pub source: SharedSource,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub referrer: Option<String>,
    /// `startup`, `daily` or `never`.
    #[serde(default)]
    pub refresh: String,
    /// `ask`, `auto`, `custom` or `off`.
    #[serde(default)]
    pub guide_mode: String,
    #[serde(default)]
    pub guide_url: Option<String>,
}

/// Of a favorite: the last name it was seen with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FavoriteValue {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderValue {
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryValue {
    pub played_at: i64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressValue {
    pub position_ms: i64,
    #[serde(default)]
    pub duration_ms: Option<i64>,
    #[serde(default)]
    pub watched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackRefValue {
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    pub ordinal: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackValue {
    #[serde(default)]
    pub audio: Option<TrackRefValue>,
    #[serde(default)]
    pub subtitles_off: bool,
    #[serde(default)]
    pub subtitles: Option<TrackRefValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberValue {
    pub public_key: String,
    pub name: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub version: String,
}

/// Bytes as lower-case hexadecimal.
pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != 2 * N || !text.is_ascii() {
        return None;
    }
    let mut out = [0; N];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}
