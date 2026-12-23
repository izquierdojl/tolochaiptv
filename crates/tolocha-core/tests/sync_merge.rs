//! Specification 005, R-64 and data-model.md "Combinar" and "Al unirse".
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use serde_json::json;
use tolocha_core::sync::clock::{DeviceId, HybridClock, Stamp};
use tolocha_core::sync::item::{Item, Kind, ListUid};
use tolocha_core::sync::merge::{Horizons, State, join_merge, merge, name_duplicates, unify};

const A: DeviceId = DeviceId([1; 16]);
const L1: ListUid = ListUid([10; 16]);
const L2: ListUid = ListUid([20; 16]);

fn at(ms: u64) -> Stamp {
    Stamp {
        ms,
        counter: 0,
        device: A,
    }
}

fn item(list: ListUid, kind: Kind, key: &str, ms: u64) -> Item {
    Item {
        list,
        kind,
        key: key.into(),
        stamp: at(ms),
        deleted: false,
        value: json!({ "v": ms }),
    }
}

fn gone(list: ListUid, kind: Kind, key: &str, ms: u64) -> Item {
    Item {
        deleted: true,
        value: serde_json::Value::Null,
        ..item(list, kind, key, ms)
    }
}

fn list(uid: ListUid, name: &str, url: &str, ms: u64) -> Item {
    Item {
        value: json!({ "name": name, "source": { "kind": "url", "url": url } }),
        ..item(uid, Kind::List, "", ms)
    }
}

fn state(items: impl IntoIterator<Item = Item>) -> State {
    let mut s = State::default();
    merge(&mut s, items, &Horizons::new());
    s
}

fn alive(s: &State, list: ListUid, kind: Kind, key: &str) -> Option<u64> {
    s.get(list, &kind, key)
        .filter(|i| !i.deleted)
        .map(|i| i.stamp.ms)
}

#[test]
fn the_newest_wins_and_merging_again_changes_nothing() {
    let mut s = state([item(L1, Kind::Favorite, "id:a", 5)]);
    let changed = merge(
        &mut s,
        [gone(L1, Kind::Favorite, "id:a", 3)],
        &Horizons::new(),
    );
    assert!(changed.is_empty());
    assert_eq!(alive(&s, L1, Kind::Favorite, "id:a"), Some(5));
    let changed = merge(
        &mut s,
        [gone(L1, Kind::Favorite, "id:a", 9)],
        &Horizons::new(),
    );
    assert_eq!(changed.len(), 1);
    assert_eq!(alive(&s, L1, Kind::Favorite, "id:a"), None);
    let changed = merge(
        &mut s,
        [gone(L1, Kind::Favorite, "id:a", 9)],
        &Horizons::new(),
    );
    assert!(changed.is_empty(), "no echoes");
}

#[test]
fn a_deleted_list_stays_deleted_and_takes_everything() {
    let mut s = state([
        list(L1, "Uno", "http://a.test/1", 100),
        item(L1, Kind::Favorite, "id:a", 100),
    ]);
    merge(&mut s, [gone(L1, Kind::List, "", 1)], &Horizons::new());
    assert!(s.get(L1, &Kind::List, "").unwrap().deleted);
    assert!(s.get(L1, &Kind::Favorite, "id:a").is_none());
    merge(
        &mut s,
        [
            list(L1, "Uno", "http://a.test/1", 500),
            item(L1, Kind::Favorite, "id:a", 500),
        ],
        &Horizons::new(),
    );
    assert!(s.get(L1, &Kind::List, "").unwrap().deleted);
    assert!(s.get(L1, &Kind::Favorite, "id:a").is_none());
}

#[test]
fn a_removed_member_does_not_return() {
    let zero = ListUid::NONE;
    let mut s = state([gone(zero, Kind::Member, "d1", 2)]);
    merge(
        &mut s,
        [item(zero, Kind::Member, "d1", 9)],
        &Horizons::new(),
    );
    assert!(s.get(zero, &Kind::Member, "d1").unwrap().deleted);
}

#[test]
fn clearing_history_drops_what_is_older() {
    let mut s = state([
        item(L1, Kind::History, "id:a", 5),
        item(L1, Kind::Progress, "id:a", 7),
        item(L1, Kind::History, "id:b", 20),
        item(L1, Kind::Favorite, "id:a", 5),
    ]);
    merge(
        &mut s,
        [item(L1, Kind::HistoryClear, "", 10)],
        &Horizons::new(),
    );
    assert!(s.get(L1, &Kind::History, "id:a").is_none());
    assert!(s.get(L1, &Kind::Progress, "id:a").is_none());
    assert_eq!(alive(&s, L1, Kind::History, "id:b"), Some(20));
    assert_eq!(alive(&s, L1, Kind::Favorite, "id:a"), Some(5));
    merge(
        &mut s,
        [item(L1, Kind::History, "id:c", 9)],
        &Horizons::new(),
    );
    assert!(s.get(L1, &Kind::History, "id:c").is_none());
}

#[test]
fn below_the_horizon_only_what_is_known_is_taken() {
    let mut s = state([item(L1, Kind::History, "id:a", 2)]);
    let horizons = Horizons::from([(L1, at(10))]);
    merge(
        &mut s,
        [
            item(L1, Kind::History, "id:a", 5),
            item(L1, Kind::History, "id:old", 5),
            item(L1, Kind::Progress, "id:old", 5),
            item(L1, Kind::Favorite, "id:old", 5),
            item(L1, Kind::History, "id:new", 11),
        ],
        &horizons,
    );
    assert_eq!(alive(&s, L1, Kind::History, "id:a"), Some(5));
    assert!(s.get(L1, &Kind::History, "id:old").is_none());
    assert!(s.get(L1, &Kind::Progress, "id:old").is_none());
    assert_eq!(alive(&s, L1, Kind::Favorite, "id:old"), Some(5));
    assert_eq!(alive(&s, L1, Kind::History, "id:new"), Some(11));
}

#[test]
fn two_lists_with_one_name_keep_both() {
    let mut s = state([
        list(L1, "Casa", "http://a.test/1", 1),
        list(L2, "casa", "http://a.test/2", 2),
    ]);
    let mut clock = HybridClock::new(A);
    let renamed = name_duplicates(&mut s, &mut clock, 100);
    assert_eq!(renamed.len(), 1);
    assert_eq!(renamed[0].list, L2, "the greater uid");
    assert_eq!(renamed[0].value["name"], "casa (2)");
    assert!(renamed[0].stamp.ms == 100, "so that it spreads");
    assert!(name_duplicates(&mut s, &mut clock, 200).is_empty());
}

#[test]
fn the_same_list_takes_the_uid_of_the_group() {
    let group = state([list(L1, "Uno", "http://a.test/1", 1)]);
    let mine = state([
        list(L2, "Otro nombre", "http://a.test/1", 9),
        item(L2, Kind::Favorite, "id:a", 9),
    ]);
    let mine = unify(mine, &group);
    assert!(mine.get(L2, &Kind::List, "").is_none());
    assert_eq!(alive(&mine, L1, Kind::Favorite, "id:a"), Some(9));
    assert_eq!(alive(&mine, L1, Kind::List, ""), Some(9));
}

/// Every row of the table "Al unirse".
#[test]
fn joining_never_loses_what_one_side_keeps() {
    let mut clock = HybridClock::new(A);
    let now = 1_000;
    // Both alive: the greater stamp.
    let out = join_merge(
        state([item(L1, Kind::Favorite, "id:a", 5)]),
        state([item(L1, Kind::Favorite, "id:a", 8)]),
        &mut clock,
        now,
    );
    assert_eq!(alive(&out, L1, Kind::Favorite, "id:a"), Some(8));

    // Alive here, deleted in the group, however late: stays, stamped anew.
    let out = join_merge(
        state([item(L1, Kind::Favorite, "id:a", 5)]),
        state([gone(L1, Kind::Favorite, "id:a", 900)]),
        &mut clock,
        now,
    );
    assert_eq!(alive(&out, L1, Kind::Favorite, "id:a"), Some(now));

    // Alive here, older than the group's "clear history": stays.
    let out = join_merge(
        state([item(L1, Kind::History, "id:a", 5)]),
        state([item(L1, Kind::HistoryClear, "", 50)]),
        &mut clock,
        now,
    );
    assert!(alive(&out, L1, Kind::History, "id:a").unwrap() > 50);

    // A list deleted by the group comes back with another uid.
    let out = join_merge(
        state([
            list(L1, "Uno", "http://a.test/1", 5),
            item(L1, Kind::Favorite, "id:a", 5),
        ]),
        state([gone(L1, Kind::List, "", 900)]),
        &mut clock,
        now,
    );
    assert!(out.get(L1, &Kind::List, "").unwrap().deleted);
    let new = out
        .lists()
        .into_iter()
        .find(|&uid| uid != L1)
        .expect("the list is back");
    assert_eq!(alive(&out, new, Kind::Favorite, "id:a"), Some(now));
    assert!(alive(&out, new, Kind::List, "").is_some());

    // Deleted here, alive in the group: alive.
    let out = join_merge(
        state([
            gone(L1, Kind::Favorite, "id:a", 900),
            gone(L2, Kind::List, "", 900),
        ]),
        state([
            item(L1, Kind::Favorite, "id:a", 5),
            list(L2, "Dos", "http://a.test/2", 5),
        ]),
        &mut clock,
        now,
    );
    assert_eq!(alive(&out, L1, Kind::Favorite, "id:a"), Some(5));
    assert_eq!(alive(&out, L2, Kind::List, ""), Some(5));

    // Only here: stays. My "clear history" does not clear the group's.
    let out = join_merge(
        state([
            item(L1, Kind::Favorite, "id:mine", 5),
            item(L1, Kind::HistoryClear, "", 900),
        ]),
        state([item(L1, Kind::History, "id:theirs", 5)]),
        &mut clock,
        now,
    );
    assert_eq!(alive(&out, L1, Kind::Favorite, "id:mine"), Some(5));
    assert_eq!(alive(&out, L1, Kind::History, "id:theirs"), Some(5));
}

fn any_item() -> impl Strategy<Value = Item> {
    let kind = prop_oneof![
        Just(Kind::List),
        Just(Kind::Favorite),
        Just(Kind::History),
        Just(Kind::HistoryClear),
        Just(Kind::Progress),
        Just(Kind::Member),
    ];
    (0..2u8, kind, 0..3u8, 0..12u64, any::<bool>()).prop_map(|(list, kind, key, ms, deleted)| {
        let list = if list == 0 { L1 } else { L2 };
        let key = match kind {
            Kind::List | Kind::HistoryClear => String::new(),
            _ => format!("id:{key}"),
        };
        // Clearing history is never undone.
        let deleted = deleted && kind != Kind::HistoryClear;
        Item {
            list: if kind == Kind::Member {
                ListUid::NONE
            } else {
                list
            },
            kind,
            key,
            stamp: at(ms),
            deleted,
            value: json!({ "v": ms }),
        }
    })
}

proptest! {
    /// Whatever the order and however repeated, every device ends with the same.
    #[test]
    fn any_order_gives_the_same(items in proptest::collection::vec(any_item(), 0..24), cut in 0..24usize) {
        let all = state(items.clone());
        let mut reversed = items.clone();
        reversed.reverse();
        prop_assert_eq!(&state(reversed), &all);
        let cut = cut.min(items.len());
        let (left, right) = items.split_at(cut);
        let mut one = state(left.to_vec());
        merge(&mut one, state(right.to_vec()).into_items(), &Horizons::new());
        prop_assert_eq!(&one, &all);
        let mut other = state(right.to_vec());
        merge(&mut other, state(left.to_vec()).into_items(), &Horizons::new());
        prop_assert_eq!(&other, &all);
        let again = merge(&mut one, items, &Horizons::new());
        prop_assert!(again.is_empty());
    }
}
