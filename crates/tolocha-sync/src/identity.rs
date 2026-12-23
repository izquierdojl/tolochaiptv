//! The keys of this device and the group it belongs to (data-model.md "Dispositivo y
//! grupo"), kept in the secret store; and the members, which are shared items.

use serde::{Deserialize, Serialize};
use tolocha_core::ports::{ChangeLog, SecretId, SecretStore};
use tolocha_core::redact::SecretUrl;
use tolocha_core::sync::clock::{DeviceId, HybridClock};
use tolocha_core::sync::item::{Item, Kind, ListUid};
use tolocha_core::sync::merge::{Horizons, State, merge};
use tolocha_core::sync::value::{MemberValue, from_hex, to_hex};

use crate::channel::Keys;
use crate::{Error, Result, now_ms};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    /// Both in hexadecimal.
    pub group_id: String,
    pub announce_key: String,
}

impl Group {
    pub fn announce_key(&self) -> Option<[u8; 32]> {
        from_hex(&self.announce_key)
    }
}

#[derive(Serialize, Deserialize)]
struct Stored {
    private_key: String,
    public_key: String,
    group: Option<Group>,
}

#[derive(Clone)]
pub struct Identity {
    pub keys: Keys,
    pub group: Option<Group>,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Identity")
            .field("in_group", &self.group.is_some())
            .finish_non_exhaustive()
    }
}

impl Identity {
    /// The saved identity, or new keys that are not saved yet.
    pub fn load(secrets: &dyn SecretStore) -> Result<Self> {
        let saved = secrets
            .get(SecretId::Identity)
            .map_err(|_| Error::Storage)?;
        let stored = saved.and_then(|s| serde_json::from_str::<Stored>(s.expose()).ok());
        if let Some(stored) = stored
            && let (Some(private), Some(public)) =
                (from_hex(&stored.private_key), from_hex(&stored.public_key))
        {
            return Ok(Self {
                keys: Keys { private, public },
                group: stored.group,
            });
        }
        Ok(Self {
            keys: Keys::generate()?,
            group: None,
        })
    }

    pub fn save(&self, secrets: &dyn SecretStore) -> Result<()> {
        let stored = Stored {
            private_key: to_hex(&self.keys.private),
            public_key: to_hex(&self.keys.public),
            group: self.group.clone(),
        };
        let text = serde_json::to_string(&stored).map_err(|_| Error::Storage)?;
        secrets
            .put(SecretId::Identity, &SecretUrl::new(text))
            .map_err(|_| Error::Storage)
    }
}

/// The same data without any member: those of a group left behind are not carried to a new
/// one, and leave no mark.
pub fn without_members(state: State) -> State {
    let items: Vec<Item> = state
        .into_items()
        .into_iter()
        .filter(|i| i.kind != Kind::Member)
        .collect();
    let mut out = State::default();
    merge(&mut out, items, &Horizons::new());
    out
}

/// The item of a member: the device and the keys it joined with. A removal is for ever, so a
/// device that comes back does it with new keys, and as a new item.
pub(crate) fn member_key(device: DeviceId, public: &[u8; 32]) -> String {
    format!("{}:{}", to_hex(&device.0), to_hex(public))
}

/// The devices of the group.
pub fn members(state: &State) -> Vec<(DeviceId, MemberValue)> {
    state
        .items()
        .filter(|i| i.kind == Kind::Member && !i.deleted)
        .filter_map(|i| {
            let (device, _) = i.key.split_once(':')?;
            let device = DeviceId(from_hex(device)?);
            Some((device, MemberValue::deserialize(&i.value).ok()?))
        })
        .collect()
}

/// Whether the device with these keys was taken out of the group.
pub(crate) fn removed(state: &State, device: DeviceId, public: &[u8; 32]) -> bool {
    state
        .get(ListUid::NONE, &Kind::Member, &member_key(device, public))
        .is_some_and(|i| i.deleted)
}

/// Adds or changes a member, or takes it out with `None`, with a newer mark than any known.
pub fn set_member(
    changes: &dyn ChangeLog,
    device: DeviceId,
    value: Option<&MemberValue>,
) -> Result<()> {
    let state = changes.state()?;
    let mut clock = HybridClock::new(changes.device()?);
    for item in state.items() {
        clock.observe(item.stamp);
    }
    let key = value
        .and_then(|v| from_hex::<32>(&v.public_key))
        .map(|public| member_key(device, &public));
    let prefix = format!("{}:", to_hex(&device.0));
    // Whatever this device was before is gone.
    let mut items: Vec<Item> = state
        .items()
        .filter(|i| i.kind == Kind::Member && !i.deleted)
        .filter(|i| i.key.starts_with(&prefix) && Some(&i.key) != key.as_ref())
        .map(|i| Item {
            stamp: clock.tick(now_ms()),
            deleted: true,
            value: serde_json::Value::Null,
            ..i.clone()
        })
        .collect();
    if let (Some(value), Some(key)) = (value, key) {
        items.push(Item {
            list: ListUid::NONE,
            kind: Kind::Member,
            key,
            stamp: clock.tick(now_ms()),
            deleted: false,
            value: serde_json::to_value(value).map_err(|_| Error::Storage)?,
        });
    }
    changes.apply(items)?;
    Ok(())
}
