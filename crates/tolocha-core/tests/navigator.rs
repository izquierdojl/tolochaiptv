//! T065 — Navigator: visible groups, circular neighbours, jump by number (FR-011, FR-015,
//! FR-016, FR-038; data-model.md Channel.number).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;
use std::sync::Arc;

use tolocha_core::navigator::Navigator;
use tolocha_core::snapshot::PlaylistSnapshot;

const LIST: &str = "#EXTM3U
#EXTINF:-1,Suelto
http://e/s
#EXTINF:-1 tvg-chno=\"7\" group-title=\"Noticias\",N1
http://e/n1
#EXTINF:-1 tvg-chno=\"8\" group-title=\"Noticias\",N2
http://e/n2
#EXTINF:-1 tvg-chno=\"9\" group-title=\"Noticias\",N3
http://e/n3
#EXTINF:-1 tvg-chno=\"20\" group-title=\"Adultos\",A1
http://e/a1
#EXTINF:-1 tvg-chno=\"30\" group-title=\"Deportes\",D1
http://e/d1
";

fn snapshot() -> Arc<PlaylistSnapshot> {
    Arc::new(tolocha_core::m3u::parse(LIST.as_bytes()).unwrap())
}

fn index_of(s: &PlaylistSnapshot, name: &str) -> u32 {
    s.channels.iter().find(|c| c.name == name).unwrap().index
}

fn group_names(nav: &Navigator) -> Vec<String> {
    nav.visible_groups()
        .iter()
        .map(|&g| nav.snapshot().groups[g as usize].name.clone())
        .collect()
}

#[test]
fn visible_groups_keep_list_order_with_ungrouped_last() {
    let nav = Navigator::new(snapshot(), &HashSet::new());
    assert_eq!(group_names(&nav), ["Noticias", "Adultos", "Deportes", ""]);
}

#[test]
fn hidden_groups_disappear_from_navigation_zapping_and_numbers() {
    let hidden = HashSet::from(["adultos".to_owned()]);
    let s = snapshot();
    let nav = Navigator::new(Arc::clone(&s), &hidden);
    assert_eq!(group_names(&nav), ["Noticias", "Deportes", ""]);
    assert!(nav.by_number(20).is_none());
    let a1 = index_of(&s, "A1");
    assert!(nav.is_channel_hidden(a1));
    assert!(nav.hidden_mask()[s.channels[a1 as usize].group as usize]);
}

#[test]
fn zapping_is_circular_within_the_group() {
    let s = snapshot();
    let nav = Navigator::new(Arc::clone(&s), &HashSet::new());
    let (n1, n2, n3) = (index_of(&s, "N1"), index_of(&s, "N2"), index_of(&s, "N3"));
    assert_eq!(nav.neighbor(n1, 1), Some(n2));
    assert_eq!(nav.neighbor(n3, 1), Some(n1), "wraps at the end");
    assert_eq!(nav.neighbor(n1, -1), Some(n3), "wraps at the start");
    let d1 = index_of(&s, "D1");
    assert_eq!(nav.neighbor(d1, 1), Some(d1), "single channel group");
    assert_eq!(nav.neighbor(999, 1), None);
}

#[test]
fn jump_by_number_uses_the_list_numbers() {
    let s = snapshot();
    let nav = Navigator::new(Arc::clone(&s), &HashSet::new());
    assert_eq!(nav.by_number(8), Some(index_of(&s, "N2")));
    assert_eq!(nav.by_number(30), Some(index_of(&s, "D1")));
    assert_eq!(nav.by_number(31), None, "not found");
    assert_eq!(nav.by_number(0), None);
}

#[test]
fn channels_of_a_group() {
    let s = snapshot();
    let nav = Navigator::new(Arc::clone(&s), &HashSet::new());
    let noticias = nav.visible_groups()[0];
    let names: Vec<&str> = nav
        .channels(noticias)
        .map(|i| s.channels[i as usize].name.as_str())
        .collect();
    assert_eq!(names, ["N1", "N2", "N3"]);
    assert_eq!(nav.channels(99).len(), 0);
}
