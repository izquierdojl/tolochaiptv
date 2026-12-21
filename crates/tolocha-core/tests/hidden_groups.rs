//! T105 — hidden groups (FR-038, FR-027; data-model.md HiddenGroup.playlist_id,
//! HiddenGroup.group_norm).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;
use std::sync::Arc;

use tolocha_core::navigator::{Navigator, group_norm};
use tolocha_core::ports::CancelToken;
use tolocha_core::search::{Scope, SearchIndex};
use tolocha_core::snapshot::PlaylistSnapshot;

fn snapshot(list: &str) -> Arc<PlaylistSnapshot> {
    Arc::new(tolocha_core::m3u::parse(list.as_bytes()).unwrap())
}

const LIST: &str = "#EXTM3U
#EXTINF:-1,Suelto
http://e/s
#EXTINF:-1 group-title=\"Deportes HD\",Gol
http://e/g
#EXTINF:-1 group-title=\"Noticias\",Telediario
http://e/t
";

fn names(nav: &Navigator) -> Vec<String> {
    nav.visible_groups()
        .iter()
        .map(|&g| nav.snapshot().groups[g as usize].name.clone())
        .collect()
}

#[test]
fn hidden_groups_leave_navigation_zapping_and_search() {
    let s = snapshot(LIST);
    let deportes = s.groups.iter().find(|g| g.name == "Deportes HD").unwrap();
    // Quality words are not stripped from group names.
    assert_eq!(group_norm(deportes), "deportes hd");
    let hidden: HashSet<String> = [group_norm(deportes)].into();
    let nav = Navigator::new(Arc::clone(&s), &hidden);
    assert_eq!(names(&nav), ["Noticias", ""]);

    let gol = s.channels.iter().find(|c| c.name == "Gol").unwrap().index;
    let tele = s
        .channels
        .iter()
        .find(|c| c.name == "Telediario")
        .unwrap()
        .index;
    assert!(nav.is_channel_hidden(gol));
    assert_eq!(
        nav.neighbor(tele, 1),
        Some(tele),
        "zapping stays in the visible group"
    );

    let index = SearchIndex::build(Arc::clone(&s));
    let found = index
        .query("gol", Scope::All, nav.hidden_mask(), &CancelToken::new())
        .unwrap();
    assert!(found.is_empty());
}

#[test]
fn ungrouped_is_the_empty_name_and_hiding_survives_a_refresh() {
    let s = snapshot(LIST);
    let ungrouped = s.groups.iter().find(|g| g.is_ungrouped()).unwrap();
    assert_eq!(group_norm(ungrouped), "");
    let hidden: HashSet<String> = ["".to_owned(), "deportes hd".to_owned()].into();
    assert_eq!(
        names(&Navigator::new(Arc::clone(&s), &hidden)),
        ["Noticias"]
    );

    // After a refresh the group comes in another case and with accents: still hidden.
    let refreshed = snapshot(
        "#EXTM3U\n#EXTINF:-1 group-title=\"DEPORTES  HD\",Gol\nhttp://x/g\n#EXTINF:-1 group-title=\"Noticias\",T\nhttp://x/t\n",
    );
    assert_eq!(names(&Navigator::new(refreshed, &hidden)), ["Noticias"]);
}
