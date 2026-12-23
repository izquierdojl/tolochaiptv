//! Two versions of the shared data into one (data-model.md "Combinar" and "Al unirse").

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::Value;

use super::clock::{HybridClock, Stamp};
use super::item::{Item, Kind, ListUid};
use crate::model::PlaylistName;

/// The newest stamp a list has forgotten because of its limits, per list.
pub type Horizons = HashMap<ListUid, Stamp>;

type Id = (ListUid, Kind, String);

/// The shared data: one item for each thing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    items: BTreeMap<Id, Item>,
}

fn id(item: &Item) -> Id {
    (item.list, item.kind.clone(), item.key.clone())
}

/// Whether `new` takes the place of `old`, the same thing.
fn wins(new: &Item, old: &Item) -> bool {
    // A deleted list and a removed member do not return, whatever the clocks say.
    let permanent = matches!(new.kind, Kind::List | Kind::Member);
    if permanent && new.deleted != old.deleted {
        return new.deleted;
    }
    if new.stamp != old.stamp {
        return new.stamp > old.stamp;
    }
    // The same stamp twice only happens with old data: any rule will do if all follow it.
    (new.deleted, new.value.to_string()) > (old.deleted, old.value.to_string())
}

/// What "clear history" wipes.
fn is_history(kind: &Kind) -> bool {
    matches!(kind, Kind::History | Kind::Progress)
}

impl State {
    pub fn get(&self, list: ListUid, kind: &Kind, key: &str) -> Option<&Item> {
        self.items.get(&(list, kind.clone(), key.to_owned()))
    }

    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
    }

    pub fn into_items(self) -> Vec<Item> {
        self.items.into_values().collect()
    }

    /// Every list that has something.
    pub fn lists(&self) -> BTreeSet<ListUid> {
        self.items
            .keys()
            .map(|k| k.0)
            .filter(|&uid| uid != ListUid::NONE)
            .collect()
    }

    fn list_deleted(&self, list: ListUid) -> bool {
        self.get(list, &Kind::List, "").is_some_and(|i| i.deleted)
    }

    fn cleared(&self, list: ListUid) -> Option<Stamp> {
        self.get(list, &Kind::HistoryClear, "").map(|i| i.stamp)
    }

    fn accepts(&self, item: &Item, horizons: &Horizons) -> bool {
        if item.kind != Kind::List && self.list_deleted(item.list) {
            return false;
        }
        if is_history(&item.kind) {
            if self.cleared(item.list).is_some_and(|at| item.stamp < at) {
                return false;
            }
            let forgotten = horizons.get(&item.list).is_some_and(|&h| item.stamp <= h);
            if forgotten && !self.items.contains_key(&id(item)) {
                return false;
            }
        }
        self.items.get(&id(item)).is_none_or(|old| wins(item, old))
    }

    /// Removes what a deletion or a "clear history" just applied takes with it.
    fn sweep(&mut self, item: &Item) {
        match item.kind {
            Kind::List if item.deleted => self
                .items
                .retain(|k, _| k.0 != item.list || k.1 == Kind::List),
            Kind::HistoryClear => self
                .items
                .retain(|k, i| k.0 != item.list || !is_history(&k.1) || i.stamp >= item.stamp),
            _ => {}
        }
    }

    fn put(&mut self, item: Item) {
        self.sweep(&item);
        self.items.insert(id(&item), item);
    }
}

/// Merges `incoming` into `state` and returns what changed. The same items in any order, any
/// number of times, give the same state.
pub fn merge(
    state: &mut State,
    incoming: impl IntoIterator<Item = Item>,
    horizons: &Horizons,
) -> Vec<Item> {
    let mut changed = Vec::new();
    for item in incoming {
        if state.accepts(&item, horizons) {
            changed.push(item.clone());
            state.put(item);
        }
    }
    // A later item of the same call may have swept or replaced an earlier one.
    changed.retain(|i| state.items.get(&id(i)) == Some(i));
    changed
}

/// Gives " (2)" to the list with the greater uid of two with one name, with a new stamp so
/// that the change spreads. Returns the renamed ones.
pub fn name_duplicates(state: &mut State, clock: &mut HybridClock, now_ms: u64) -> Vec<Item> {
    let mut taken = BTreeSet::new();
    let mut renamed = Vec::new();
    // The order of the map is by uid, so the lesser keeps the name on every device.
    for item in state.items.values() {
        if item.kind != Kind::List || item.deleted {
            continue;
        }
        let Some(name) = item.value.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Ok(name) = PlaylistName::new(name) else {
            continue;
        };
        if taken.insert(name.uniqueness_key()) {
            continue;
        }
        let mut number = 2;
        let free = loop {
            let candidate = format!("{} ({number})", name.as_str());
            number += 1;
            if let Ok(candidate) = PlaylistName::new(candidate.clone())
                && !taken.contains(&candidate.uniqueness_key())
            {
                taken.insert(candidate.uniqueness_key());
                break candidate.as_str().to_owned();
            }
            if number > 1000 {
                break candidate;
            }
        };
        let mut item = item.clone();
        item.value["name"] = Value::String(free);
        renamed.push(item);
    }
    for item in &mut renamed {
        item.stamp = clock.tick(now_ms);
        state.put(item.clone());
    }
    renamed
}

/// What makes two lists the same one: the address, or the content of a file.
pub fn source(item: &Item) -> Option<String> {
    let source = item.value.get("source")?;
    let field = match source.get("kind")?.as_str()? {
        "url" => "url",
        "file" => "hash",
        _ => return None,
    };
    let text = source.get(field)?.as_str()?;
    (!text.is_empty()).then(|| format!("{field}:{text}"))
}

/// Gives the lists of `mine` that `theirs` already has, under another uid, the uid of
/// `theirs` (data-model.md "Listas equivalentes").
pub fn unify(mine: State, theirs: &State) -> State {
    let live = |i: &&Item| i.kind == Kind::List && !i.deleted;
    let mut known: HashMap<String, ListUid> = theirs
        .items()
        .filter(live)
        .filter_map(|i| Some((source(i)?, i.list)))
        .collect();
    let mine_lists = mine.lists();
    let renames: HashMap<ListUid, ListUid> = mine
        .items()
        .filter(live)
        .filter_map(|i| {
            let uid = known.remove(&source(i)?)?;
            // Not onto a list of mine that is another one.
            (uid != i.list && !mine_lists.contains(&uid)).then_some((i.list, uid))
        })
        .collect();
    let mut out = State::default();
    for mut item in mine.into_items() {
        if let Some(&uid) = renames.get(&item.list) {
            item.list = uid;
        }
        out.items.insert(id(&item), item);
    }
    out
}

/// The one-time merge of a device that joins a group (data-model.md "Al unirse"): what either
/// side keeps alive stays, and the deletions of neither take anything from the other.
pub fn join_merge(mine: State, theirs: State, clock: &mut HybridClock, now_ms: u64) -> State {
    for item in theirs.items() {
        clock.observe(item.stamp);
    }
    let mine = unify(mine, &theirs);
    // A list the group deleted and this device keeps comes back as another one.
    let revived: HashMap<ListUid, ListUid> = mine
        .items()
        .filter(|i| i.kind == Kind::List && !i.deleted && theirs.list_deleted(i.list))
        .map(|i| (i.list, fresh_uid(i.list, clock.device())))
        .collect();
    let mut out = theirs;
    for mut item in mine.into_items() {
        // Own deletions are forgotten.
        if item.deleted || item.kind == Kind::HistoryClear {
            continue;
        }
        if let Some(&uid) = revived.get(&item.list) {
            item.list = uid;
            item.stamp = clock.tick(now_ms);
            out.items.insert(id(&item), item);
            continue;
        }
        if out.list_deleted(item.list) {
            continue;
        }
        let cleared =
            is_history(&item.kind) && out.cleared(item.list).is_some_and(|at| item.stamp < at);
        match out.items.get(&id(&item)) {
            Some(old) if old.deleted => item.stamp = clock.tick(now_ms),
            Some(old) if !wins(&item, old) => continue,
            Some(_) => {}
            None if cleared => item.stamp = clock.tick(now_ms),
            None => {}
        }
        out.items.insert(id(&item), item);
    }
    out
}

/// The uid of a list recovered on `device`: not the deleted one, and the same if repeated.
pub fn fresh_uid(old: ListUid, device: super::clock::DeviceId) -> ListUid {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&old.0);
    hasher.update(&device.0);
    let mut uid = [0; 16];
    uid.copy_from_slice(&hasher.finalize().as_bytes()[..16]);
    ListUid(uid)
}
