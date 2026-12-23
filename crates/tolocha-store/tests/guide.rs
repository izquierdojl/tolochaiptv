//! Specification 005: the guides kept on this device (data-model.md `guides/<id>.sqlite`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};

use tolocha_core::guide::matching::LinkTable;
use tolocha_core::guide::{GuideError, GuideSummary};
use tolocha_core::model::PlaylistId;
use tolocha_core::ports::GuideStore;
use tolocha_store::guide::SqliteGuides;

mod common;

const P: PlaylistId = PlaylistId(1);
/// 2026-12-23 12:00 UTC.
const NOW: i64 = 1_798_027_200;

fn channels() -> Vec<(Option<String>, String)> {
    vec![
        (Some("uno.es".into()), "La Uno".into()),
        (None, "Dos HD".into()),
    ]
}

fn programme(channel: &str, start: &str, stop: &str, title: &str) -> String {
    format!(
        "<programme start=\"{start} +0000\" stop=\"{stop} +0000\" channel=\"{channel}\">\
         <title>{title}</title><desc>Sobre {title}</desc></programme>"
    )
}

fn guide(programmes: &[String]) -> Vec<u8> {
    format!(
        "<tv><channel id=\"dos\"><display-name>Dos</display-name></channel>{}</tv>",
        programmes.concat()
    )
    .into_bytes()
}

fn sample() -> Vec<u8> {
    guide(&[
        programme("uno.es", "20261223110000", "20261223123000", "Ahora"),
        programme("uno.es", "20261223123000", "20261223130000", "Luego"),
        programme("uno.es", "20261220000000", "20261220010000", "Antiguo"),
        programme("dos", "20261223130000", "20261223140000", "Pronto"),
        programme("ajeno", "20261223110000", "20261223130000", "Otro canal"),
    ])
}

fn load(guides: &SqliteGuides, bytes: Vec<u8>) -> Result<GuideSummary, GuideError> {
    guides.replace(
        P,
        &channels(),
        Box::new(std::io::Cursor::new(bytes)),
        "es",
        NOW,
    )
}

fn titles_now(guides: &SqliteGuides) -> Vec<(u32, Option<String>, Option<String>)> {
    guides
        .now_next(P, NOW)
        .unwrap()
        .into_iter()
        .map(|(n, found)| {
            (
                n,
                found.current.map(|s| s.title),
                found.next.map(|s| s.title),
            )
        })
        .collect()
}

#[test]
fn only_the_channels_of_the_playlist_are_kept_and_linked() {
    let dir = common::temp_dir();
    let guides = SqliteGuides::new(&dir);
    assert!(guides.now_next(P, NOW).unwrap().is_empty(), "no guide yet");
    assert!(guides.links(P).unwrap().is_empty());
    let summary = load(&guides, sample()).unwrap();
    assert_eq!((summary.channels, summary.programmes), (2, 3));
    let table = LinkTable::new(guides.links(P).unwrap());
    let uno = table.find(Some("uno.es"), "La Uno").unwrap();
    let dos = table.find(None, "Dos HD").unwrap();
    assert_eq!(table.find(Some("ajeno"), "Otro"), None);
    let mut now = titles_now(&guides);
    now.sort_by_key(|(n, ..)| *n);
    let mut expected = vec![
        (uno, Some("Ahora".to_owned()), Some("Luego".to_owned())),
        (dos, None, Some("Pronto".to_owned())),
    ];
    expected.sort_by_key(|(n, ..)| *n);
    assert_eq!(now, expected);
}

#[test]
fn gzip_is_read_and_other_compression_is_refused() {
    let dir = common::temp_dir();
    let guides = SqliteGuides::new(&dir);
    let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    packed.write_all(&sample()).unwrap();
    assert_eq!(
        load(&guides, packed.finish().unwrap()).unwrap().programmes,
        3
    );
    for magic in [&b"\xfd7zXZ\0rest"[..], b"PK\x03\x04rest"] {
        assert_eq!(
            load(&guides, magic.to_vec()),
            Err(GuideError::UnsupportedFormat)
        );
    }
}

#[test]
fn a_failure_leaves_the_previous_guide() {
    let dir = common::temp_dir();
    let guides = SqliteGuides::new(&dir);
    load(&guides, sample()).unwrap();
    let before = titles_now(&guides);
    assert_eq!(
        load(&guides, b"<html></html>".to_vec()),
        Err(GuideError::NotAGuide)
    );
    let other = guide(&[programme("ajeno", "20261223110000", "20261223130000", "x")]);
    assert_eq!(load(&guides, other), Err(GuideError::NoMatch));
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::TimedOut.into())
        }
    }
    assert_eq!(
        guides.replace(P, &channels(), Box::new(Broken), "es", NOW),
        Err(GuideError::Timeout)
    );
    assert_eq!(titles_now(&guides), before);
    let left: Vec<_> = std::fs::read_dir(dir.join("guides"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["1.sqlite"], "nothing half built stays");
    // Also after opening again: it is on disk.
    assert_eq!(titles_now(&SqliteGuides::new(&dir)), before);
}

#[test]
fn removing_a_playlist_removes_its_guide() {
    let dir = common::temp_dir();
    let guides = SqliteGuides::new(&dir);
    load(&guides, sample()).unwrap();
    guides.remove(P).unwrap();
    guides.remove(P).unwrap();
    assert!(guides.now_next(P, NOW).unwrap().is_empty());
    assert!(!dir.join("guides/1.sqlite").exists());
}

/// Specification 005, US2: the programmes of a channel between two moments, and one of them
/// with all its data. A day with a change of hour is just a range of 23 or 25 hours.
#[test]
fn the_programmes_of_a_range_and_one_in_full() {
    let dir = common::temp_dir();
    let guides = SqliteGuides::new(&dir);
    assert!(guides.day(P, 0, 0, i64::MAX).unwrap().is_empty());
    assert_eq!(guides.programme(P, 0, NOW).unwrap(), None);
    load(&guides, sample()).unwrap();
    let uno = LinkTable::new(guides.links(P).unwrap())
        .find(Some("uno.es"), "")
        .unwrap();
    let titles = |from, to| -> Vec<String> {
        guides
            .day(P, uno, from, to)
            .unwrap()
            .into_iter()
            .map(|p| p.title)
            .collect()
    };
    // Also the one that started before the range and goes on into it.
    assert_eq!(titles(NOW, NOW + 25 * 3600), ["Ahora", "Luego"]);
    assert_eq!(titles(NOW + 1800, NOW + 3600), ["Luego"]);
    assert!(titles(NOW + 3600, NOW + 7200).is_empty());
    let start = guides.day(P, uno, NOW, NOW + 1).unwrap()[0].start;
    let full = guides.programme(P, uno, start).unwrap().unwrap();
    assert_eq!(full.description.as_deref(), Some("Sobre Ahora"));
    assert_eq!((full.start, full.stop), (start, Some(start + 5400)));
    assert_eq!(guides.programme(P, uno, start + 1).unwrap(), None);
}

/// Specification 005, US3: the grid reads the rows it shows, out of hundreds of channels.
#[test]
fn a_block_of_the_grid() {
    let dir = common::temp_dir();
    let guides = SqliteGuides::new(&dir);
    let channels: Vec<(Option<String>, String)> = (0..500)
        .map(|i| (Some(format!("c{i}")), format!("Canal {i}")))
        .collect();
    let mut xml = String::from("<tv>");
    for i in 0..500 {
        for h in 0..24 {
            xml += &programme(
                &format!("c{i}"),
                &format!("20261223{h:02}0000"),
                &format!("20261223{h:02}5000"),
                &format!("{i}-{h}"),
            );
        }
    }
    xml += "</tv>";
    guides
        .replace(
            P,
            &channels,
            Box::new(std::io::Cursor::new(xml.into_bytes())),
            "es",
            NOW,
        )
        .unwrap();
    let table = LinkTable::new(guides.links(P).unwrap());
    let numbers: Vec<u32> = (100..110)
        .map(|i| table.find(Some(&format!("c{i}")), "").unwrap())
        .collect();
    let started = std::time::Instant::now();
    let block = guides.grid(P, &numbers, NOW, NOW + 3 * 3600).unwrap();
    assert!(started.elapsed() < std::time::Duration::from_millis(200));
    assert_eq!(block.len(), 10);
    let (number, slots) = &block[3];
    assert_eq!(*number, numbers[3]);
    let titles: Vec<&str> = slots.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["103-12", "103-13", "103-14"]);
    assert!(guides.grid(P, &[], NOW, NOW + 3600).unwrap().is_empty());
}
