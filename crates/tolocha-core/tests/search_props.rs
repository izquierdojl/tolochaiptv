//! T081 — every channel is found by its own normalized name; no query panics.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use proptest::prelude::*;
use tolocha_core::ports::CancelToken;
use tolocha_core::search::{Scope, SearchIndex};

fn playlist(names: &[String]) -> String {
    let mut out = String::from("#EXTM3U\n");
    for (i, name) in names.iter().enumerate() {
        out.push_str(&format!("#EXTINF:-1,{name}\nhttp://e/{i}\n"));
    }
    out
}

proptest! {
    #[test]
    fn each_channel_is_found_by_its_name(names in prop::collection::vec("[A-Za-zÁÉÍÓÚáéíóúñÑ0-9 ]{1,24}", 1..30)) {
        let Ok(snapshot) = tolocha_core::m3u::parse(playlist(&names).as_bytes()) else {
            return Ok(());
        };
        let snapshot = Arc::new(snapshot);
        let index = SearchIndex::build(Arc::clone(&snapshot));
        let none = vec![false; snapshot.groups.len()];
        for channel in &snapshot.channels {
            if channel.search_key.is_empty() {
                continue;
            }
            let found = index.query(&channel.name, Scope::All, &none, &CancelToken::new()).unwrap();
            prop_assert!(found.contains(&channel.index), "{:?} not found", channel.name);
        }
    }

    #[test]
    fn no_query_panics(query in "\\PC{0,40}") {
        let snapshot = Arc::new(tolocha_core::m3u::parse(b"#EXTM3U\n#EXTINF:-1,Telemadrid HD\nhttp://e/1\n").unwrap());
        let index = SearchIndex::build(Arc::clone(&snapshot));
        let _ = index.query(&query, Scope::All, &[false], &CancelToken::new());
        let _ = index.query(&query, Scope::Group(7), &[], &CancelToken::new());
    }
}
