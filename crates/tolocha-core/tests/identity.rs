//! T044 — ChannelKey derivation (data-model.md Channel.key, ChannelKey; FR-034).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
use common::*;
use tolocha_core::identity::ChannelKey;
use tolocha_core::m3u::parse;

fn key(s: &str) -> ChannelKey {
    s.parse().unwrap()
}

#[test]
fn unique_tvg_id_is_the_key() {
    let s = parse_fixture("basic.m3u");
    assert_eq!(by_name(&s, "La 1 HD").key, key("id:la1.es"));
}

#[test]
fn name_key_strips_quality_suffixes_and_accents() {
    let s =
        parse(b"#EXTINF:-1,Telev\xc3\xadsi\xc3\xb3n Espa\xc3\xb1ola FHD\nhttp://x/a\n").unwrap();
    assert_eq!(s.channels[0].key, key("name:television espanola"));
}

#[test]
fn duplicate_tvg_id_falls_back_to_name_and_tie_breaks() {
    let s = parse_fixture("real_sample_anon.m3u");
    // The two DAZN entries share tvg-id and base name, in the same group → ordinal tie-break.
    let dazn: Vec<_> = s
        .channels
        .iter()
        .filter(|c| c.tvg_id.as_deref() == Some("dazn1.es"))
        .collect();
    assert_eq!(dazn[0].key, key("name:es dazn 1#es deportes#1"));
    assert_eq!(dazn[1].key, key("name:es dazn 1#es deportes#2"));
    // la1.es is unique → id; the two other LA 1 entries share base and group → ordinals.
    assert_eq!(by_name(&s, "ES| LA 1 SD").key, key("id:la1.es"));
    assert_eq!(
        by_name(&s, "ES| LA 1 FHD").key,
        key("name:es la 1#es generalistas#1")
    );
    assert_eq!(
        by_name(&s, "ES| LA 1 HD").key,
        key("name:es la 1#es generalistas#2")
    );
}

#[test]
fn same_base_in_different_groups_tie_breaks_by_group() {
    let s = parse(b"#EXTINF:-1 group-title=\"A\",Cine HD\nhttp://x/1\n#EXTINF:-1 group-title=\"B\",Cine\nhttp://x/2\n").unwrap();
    assert_eq!(s.channels[0].key, key("name:cine#a"));
    assert_eq!(s.channels[1].key, key("name:cine#b"));
}

#[test]
fn keys_do_not_depend_on_urls() {
    let a = parse(b"#EXTINF:-1,Uno\nhttp://x/1?token=a\n").unwrap();
    let b = parse(b"#EXTINF:-1,Uno\nhttp://y/2?token=b\n").unwrap();
    assert_eq!(a.channels[0].key, b.channels[0].key);
}

#[test]
fn text_form_round_trips() {
    for text in [
        "id:la1.es",
        "name:cine",
        "name:cine#a",
        "name:cine#a#2",
        "name:x#",
    ] {
        assert_eq!(key(text).to_string(), text);
    }
    assert!("other:x".parse::<ChannelKey>().is_err());
    assert!("name:x#g#notanumber".parse::<ChannelKey>().is_err());
}

#[test]
fn lookup_falls_back_when_the_duplicate_disappears() {
    let s = parse(b"#EXTINF:-1 group-title=\"A\",Cine\nhttp://x/1\n").unwrap();
    assert_eq!(s.find(&key("name:cine#a")), Some(0));
    assert_eq!(s.find(&key("name:cine#a#2")), Some(0));
    assert_eq!(s.find(&key("name:otro")), None);
    assert_eq!(s.find(&key("id:nope")), None);
}
