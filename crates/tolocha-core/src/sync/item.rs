//! The things that are shared, each with its stamp (data-model.md "Elementos").

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::clock::Stamp;

/// The identifier of a list, the same on every device.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct ListUid(pub [u8; 16]);

impl ListUid {
    /// Of the items that belong to no list: the members of the group.
    pub const NONE: Self = Self([0; 16]);
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Kind {
    List,
    Favorite,
    FavoriteOrder,
    HiddenGroup,
    History,
    HistoryClear,
    Progress,
    Track,
    Member,
    /// From a newer version: kept and passed on, not applied.
    Unknown(String),
}

impl Kind {
    pub fn name(&self) -> &str {
        match self {
            Self::List => "list",
            Self::Favorite => "favorite",
            Self::FavoriteOrder => "favorite_order",
            Self::HiddenGroup => "hidden_group",
            Self::History => "history",
            Self::HistoryClear => "history_clear",
            Self::Progress => "progress",
            Self::Track => "track",
            Self::Member => "member",
            Self::Unknown(name) => name,
        }
    }
}

impl From<String> for Kind {
    fn from(name: String) -> Self {
        match name.as_str() {
            "list" => Self::List,
            "favorite" => Self::Favorite,
            "favorite_order" => Self::FavoriteOrder,
            "hidden_group" => Self::HiddenGroup,
            "history" => Self::History,
            "history_clear" => Self::HistoryClear,
            "progress" => Self::Progress,
            "track" => Self::Track,
            "member" => Self::Member,
            _ => Self::Unknown(name),
        }
    }
}

impl From<Kind> for String {
    fn from(kind: Kind) -> Self {
        kind.name().to_owned()
    }
}

/// One thing that is shared: what it is, when it last changed and its value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub list: ListUid,
    pub kind: Kind,
    /// Which one of its kind: a channel key, a group, a device; empty where there is only one.
    #[serde(default)]
    pub key: String,
    pub stamp: Stamp,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub value: Value,
}

impl Eq for Item {}
