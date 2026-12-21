//! T088 — Key reconciliation after a refresh (data-model.md ChannelKey "Conciliación al
//! actualizar"; FR-034, FR-035; SC-010).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::identity::{ChannelKey, resolve};
use tolocha_core::snapshot::PlaylistSnapshot;

fn snapshot(list: &str) -> PlaylistSnapshot {
    tolocha_core::m3u::parse(list.as_bytes()).unwrap()
}

fn name_at(s: &PlaylistSnapshot, key: &str) -> Option<String> {
    let key: ChannelKey = key.parse().unwrap();
    resolve(s, &key).map(|i| s.channels[i as usize].name.clone())
}

#[test]
fn survives_url_group_and_quality_changes() {
    let before = snapshot(
        "#EXTM3U
#EXTINF:-1 tvg-id=\"la1.es\" group-title=\"ES\",La 1 HD
http://a/1
#EXTINF:-1 group-title=\"ES\",Telemadrid HD
http://a/2
",
    );
    let after = snapshot(
        "#EXTM3U
#EXTINF:-1 tvg-id=\"la1.es\" group-title=\"Generalistas\",LA 1 FHD
http://b/1?token=x
#EXTINF:-1 group-title=\"Autonómicas\",Telemadrid 1080p
http://b/2
",
    );
    for c in &before.channels {
        assert!(resolve(&after, &c.key).is_some(), "{} lost", c.key);
    }
    assert_eq!(name_at(&after, "id:la1.es").as_deref(), Some("LA 1 FHD"));
    assert_eq!(
        name_at(&after, "name:telemadrid").as_deref(),
        Some("Telemadrid 1080p")
    );
}

#[test]
fn tie_break_degrades_when_the_duplicate_disappears() {
    let before = snapshot(
        "#EXTM3U
#EXTINF:-1 group-title=\"Deportes\",DAZN 1 HD
http://a/1
#EXTINF:-1 group-title=\"Deportes\",DAZN 1 SD
http://a/2
#EXTINF:-1 group-title=\"Otros\",DAZN 1
http://a/3
",
    );
    let keys: Vec<String> = before.channels.iter().map(|c| c.key.to_string()).collect();
    assert!(
        keys.contains(&"name:dazn 1#deportes#1".to_owned()),
        "{keys:?}"
    );
    assert!(keys.contains(&"name:dazn 1#otros".to_owned()), "{keys:?}");

    let after = snapshot("#EXTM3U\n#EXTINF:-1 group-title=\"Deportes\",DAZN 1\nhttp://b/1\n");
    assert_eq!(
        name_at(&after, "name:dazn 1#deportes#1").as_deref(),
        Some("DAZN 1")
    );
    assert_eq!(
        name_at(&after, "name:dazn 1#otros").as_deref(),
        Some("DAZN 1")
    );
}

#[test]
fn drops_only_the_ordinal_when_the_group_still_disambiguates() {
    let after = snapshot(
        "#EXTM3U
#EXTINF:-1 group-title=\"Deportes\",DAZN 1
http://b/1
#EXTINF:-1 group-title=\"Otros\",DAZN 1
http://b/2
",
    );
    let found = resolve(&after, &"name:dazn 1#deportes#2".parse().unwrap()).unwrap();
    assert_eq!(
        after.groups[after.channels[found as usize].group as usize].name,
        "Deportes"
    );
}

#[test]
fn unmatched_keys_are_not_available() {
    let after = snapshot("#EXTM3U\n#EXTINF:-1,Uno\nhttp://b/1\n");
    assert_eq!(name_at(&after, "name:dos"), None);
    assert_eq!(name_at(&after, "id:gone.es"), None);
    // A still ambiguous base does not match a key without tie-break.
    let ambiguous = snapshot(
        "#EXTM3U\n#EXTINF:-1 group-title=\"A\",Dos\nhttp://b/1\n#EXTINF:-1 group-title=\"B\",Dos\nhttp://b/2\n",
    );
    assert_eq!(name_at(&ambiguous, "name:dos"), None);
}
