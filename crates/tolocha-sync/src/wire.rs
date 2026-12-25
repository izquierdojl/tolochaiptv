//! The messages of a connection and what makes one acceptable.

use serde::{Deserialize, Serialize};
use tolocha_core::model::PlaylistName;
use tolocha_core::sync::item::{Item, Kind, ListUid};
use tolocha_core::sync::value::{
    FavoriteValue, HistoryValue, ListValue, MemberValue, OrderValue, ProgressValue, TrackValue,
    from_hex,
};

pub const PROTOCOL: u16 = 1;
/// The largest message.
pub const MAX_MESSAGE: usize = 1024 * 1024;
/// The most items of one `items` message.
pub const MAX_ITEMS: usize = 500;
/// The largest file of a list.
pub const MAX_FILE: u64 = 64 * 1024 * 1024;

const MAX_KEY: usize = 8 * 1024;
const MAX_UNKNOWN_VALUE: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ByeReason {
    NotAMember,
    Removed,
    Incompatible,
    Closing,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    Hello {
        protocol: u16,
        version: String,
        name: String,
        platform: String,
        /// In hexadecimal.
        device: String,
        /// Where this device accepts connections.
        port: u16,
    },
    Items {
        items: Vec<Item>,
        /// Only on the last message of a round.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<u64>,
    },
    Ack {
        seq: u64,
    },
    GetFile {
        hash: String,
    },
    /// The content follows in binary pieces.
    File {
        hash: String,
        size: u64,
    },
    RefreshFile {
        list: ListUid,
    },
    /// Joining: what a member of the group knows.
    Confirm {
        group_id: String,
        announce_key: String,
    },
    Ping,
    /// Nothing more to send for now. Before 0.5.1 it is unknown, and ignored.
    UpToDate,
    Bye {
        reason: ByeReason,
    },
    /// Of a later version: ignored.
    #[serde(other)]
    Unknown,
}

impl std::fmt::Debug for Message {
    /// The kind only: contents hold addresses, names and keys.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Hello { .. } => "hello",
            Self::Items { .. } => "items",
            Self::Ack { .. } => "ack",
            Self::GetFile { .. } => "get_file",
            Self::File { .. } => "file",
            Self::RefreshFile { .. } => "refresh_file",
            Self::Confirm { .. } => "confirm",
            Self::Ping => "ping",
            Self::UpToDate => "up_to_date",
            Self::Bye { .. } => "bye",
            Self::Unknown => "unknown",
        })
    }
}

/// Whether an item received can be applied.
pub fn valid(item: &Item) -> bool {
    fn is<T: serde::de::DeserializeOwned>(item: &Item) -> bool {
        T::deserialize(&item.value).is_ok()
    }
    if item.key.len() > MAX_KEY || item.kind.name().len() > 64 {
        return false;
    }
    if item.deleted {
        return true;
    }
    match item.kind {
        Kind::List => ListValue::deserialize(&item.value)
            .is_ok_and(|list| PlaylistName::new(list.name.as_str()).is_ok()),
        Kind::Favorite => is::<FavoriteValue>(item),
        Kind::FavoriteOrder => is::<OrderValue>(item),
        Kind::History => is::<HistoryValue>(item),
        Kind::Progress => is::<ProgressValue>(item),
        Kind::Track => is::<TrackValue>(item),
        Kind::Member => MemberValue::deserialize(&item.value)
            .is_ok_and(|m| from_hex::<32>(&m.public_key).is_some() && m.name.len() <= 256),
        Kind::HiddenGroup | Kind::HistoryClear => true,
        Kind::Unknown(_) => item.value.to_string().len() <= MAX_UNKNOWN_VALUE,
    }
}

/// The messages of a round: lists first as they come, `until` on the last one.
pub fn rounds(items: Vec<Item>, until: u64) -> Vec<Message> {
    let mut messages = Vec::new();
    let mut batch = Vec::new();
    let mut size = 0;
    for item in items {
        let length = serde_json::to_string(&item).map_or(0, |s| s.len());
        if !batch.is_empty() && (batch.len() == MAX_ITEMS || size + length > MAX_MESSAGE / 2) {
            messages.push(Message::Items {
                items: std::mem::take(&mut batch),
                until: None,
            });
            size = 0;
        }
        size += length;
        batch.push(item);
    }
    messages.push(Message::Items {
        items: batch,
        until: Some(until),
    });
    messages
}
