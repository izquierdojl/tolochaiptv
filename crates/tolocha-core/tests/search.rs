//! T080 — search index: spec examples, ranking, scope and hidden groups (FR-023…FR-027;
//! data-model.md Channel.search_key).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use tolocha_core::ports::CancelToken;
use tolocha_core::search::{Scope, SearchIndex};
use tolocha_core::snapshot::PlaylistSnapshot;

const LIST: &str = "#EXTM3U
#EXTINF:-1 tvg-chno=\"5\" group-title=\"Autonómicas\",Telemadrid HD
http://e/tm
#EXTINF:-1 tvg-chno=\"6\" group-title=\"Autonómicas\",Antena 3 Andalucía
http://e/a3
#EXTINF:-1 tvg-chno=\"2\" group-title=\"Autonómicas\",Telemadrid Internacional
http://e/tmi
#EXTINF:-1 tvg-chno=\"9\" group-title=\"Nacionales\",Canal Telemadrid Plus
http://e/ctp
#EXTINF:-1 tvg-chno=\"11\" group-title=\"Nacionales\",La 1
http://e/la1
#EXTINF:-1 tvg-chno=\"12\" group-title=\"Ocultos\",Telemadrid Oculto
http://e/oc
";

fn setup() -> (Arc<PlaylistSnapshot>, SearchIndex) {
    let snapshot = Arc::new(tolocha_core::m3u::parse(LIST.as_bytes()).unwrap());
    let index = SearchIndex::build(Arc::clone(&snapshot));
    (snapshot, index)
}

fn names(s: &PlaylistSnapshot, found: &[u32]) -> Vec<String> {
    found
        .iter()
        .map(|&i| s.channels[i as usize].name.clone())
        .collect()
}

fn group(s: &PlaylistSnapshot, name: &str) -> u32 {
    u32::try_from(s.groups.iter().position(|g| g.name == name).unwrap()).unwrap()
}

fn query(index: &SearchIndex, q: &str, scope: Scope, hidden: &[bool]) -> Vec<u32> {
    index.query(q, scope, hidden, &CancelToken::new()).unwrap()
}

#[test]
fn spec_examples_are_found() {
    let (s, index) = setup();
    let none = vec![false; s.groups.len()];
    for q in ["TELEMADRID", "telemadrid", "telemadri", "telemafrid"] {
        let found = names(&s, &query(&index, q, Scope::All, &none));
        assert!(
            found.contains(&"Telemadrid HD".to_owned()),
            "{q}: {found:?}"
        );
    }
    let found = names(&s, &query(&index, "andalucia", Scope::All, &none));
    assert_eq!(found, ["Antena 3 Andalucía"]);
}

#[test]
fn ranking_is_exact_prefix_contains_approximate_then_number() {
    let (s, index) = setup();
    let none = vec![false; s.groups.len()];
    let found = names(&s, &query(&index, "telemadrid", Scope::All, &none));
    assert_eq!(
        found,
        [
            "Telemadrid HD",            // exact once quality suffixes are ignored
            "Telemadrid Internacional", // prefix (number 2)
            "Telemadrid Oculto",        // prefix (number 12)
            "Canal Telemadrid Plus",    // contains
        ]
    );
    let typo = names(&s, &query(&index, "telemafrid", Scope::All, &none));
    assert_eq!(typo.len(), 4, "{typo:?}");
    assert_eq!(
        typo[0], "Telemadrid Internacional",
        "approximate ties by number"
    );
}

#[test]
fn exact_matches_come_before_approximate_ones() {
    let (s, index) = setup();
    let none = vec![false; s.groups.len()];
    let found = names(&s, &query(&index, "la 1", Scope::All, &none));
    assert_eq!(found.first().map(String::as_str), Some("La 1"));
}

#[test]
fn scope_and_hidden_groups() {
    let (s, index) = setup();
    let mut hidden = vec![false; s.groups.len()];
    hidden[group(&s, "Ocultos") as usize] = true;
    let all = names(&s, &query(&index, "telemadrid", Scope::All, &hidden));
    assert!(!all.contains(&"Telemadrid Oculto".to_owned()));
    let nacionales = Scope::Group(group(&s, "Nacionales"));
    let scoped = names(&s, &query(&index, "telemadrid", nacionales, &hidden));
    assert_eq!(scoped, ["Canal Telemadrid Plus"]);
}

#[test]
fn no_results_and_short_queries() {
    let (s, index) = setup();
    let none = vec![false; s.groups.len()];
    assert!(query(&index, "zzzz", Scope::All, &none).is_empty());
    assert!(query(&index, "   ", Scope::All, &none).is_empty());
    // Under 4 characters there is no typo tolerance.
    assert!(query(&index, "lx1", Scope::All, &none).is_empty());
}

#[test]
fn a_cancelled_query_returns_none() {
    let (s, index) = setup();
    let cancel = CancelToken::new();
    cancel.cancel();
    let none = vec![false; s.groups.len()];
    assert!(index.query("tele", Scope::All, &none, &cancel).is_none());
}
