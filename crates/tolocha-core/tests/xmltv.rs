//! Specification 005: reading an XMLTV guide (contracts/guide-xmltv.md) and the rules applied
//! when it is built (data-model.md).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use tolocha_core::guide::xmltv::{Parsed, XmltvSink, parse_time, parse_xmltv};
use tolocha_core::guide::{
    GuideChannel, GuideError, MAX_BYTES, MAX_DESCRIPTION_CHARS, Programme, settle,
};

#[derive(Default)]
struct All {
    channels: Vec<GuideChannel>,
    programmes: Vec<(String, Programme)>,
    limit: Option<usize>,
}

impl XmltvSink for All {
    fn channel(&mut self, channel: GuideChannel) {
        self.channels.push(channel);
    }
    fn programme(&mut self, channel: &str, programme: Programme) -> Result<(), GuideError> {
        if self.limit == Some(self.programmes.len()) {
            return Err(GuideError::TooLarge);
        }
        self.programmes.push((channel.to_owned(), programme));
        Ok(())
    }
}

fn read_lang(xml: &[u8], lang: &str) -> Result<(All, Parsed), GuideError> {
    let mut all = All::default();
    let parsed = parse_xmltv(&mut &xml[..], lang, MAX_BYTES, &mut all)?;
    Ok((all, parsed))
}

fn read(xml: &str) -> Result<(All, Parsed), GuideError> {
    read_lang(xml.as_bytes(), "es")
}

const FULL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE tv SYSTEM "xmltv.dtd">
<tv>
  <channel id="uno.es"><display-name>La Uno</display-name><display-name lang="en">One &amp; only</display-name></channel>
  <programme start="20261223210000 +0100" stop="20261223220000 +0100" channel="uno.es">
    <title lang="en">News</title><title lang="es">Telediario &#38; más</title>
    <sub-title>Noche</sub-title>
    <desc lang="es">Lo &lt;último&gt; &unknown; <![CDATA[de hoy]]></desc>
    <category lang="fr">Info</category>
    <episode-num system="xmltv_ns">1 . 4/10 . 0/1</episode-num>
    <credits><actor>Alguien</actor></credits>
  </programme>
  <programme start="202612232200" channel="uno.es"><title>Cine</title>
    <episode-num system="onscreen">S02E03</episode-num></programme>
</tv>"#;

#[test]
fn every_element_used_is_read() {
    let (all, parsed) = read(FULL).unwrap();
    assert_eq!(all.channels.len(), 1);
    assert_eq!(all.channels[0].id, "uno.es");
    assert_eq!(all.channels[0].names, ["La Uno", "One & only"]);
    assert_eq!((parsed.discarded, parsed.truncated), (0, false));
    let (channel, first) = &all.programmes[0];
    assert_eq!(channel, "uno.es");
    assert_eq!(first.title, "Telediario & más");
    assert_eq!(first.subtitle.as_deref(), Some("Noche"));
    assert_eq!(first.description.as_deref(), Some("Lo <último>  de hoy"));
    assert_eq!(first.category.as_deref(), Some("Info"));
    assert_eq!((first.season, first.episode), (Some(2), Some(5)));
    assert_eq!(first.start, parse_time("20261223200000 +0000").unwrap());
    assert_eq!(first.stop, Some(first.start + 3600));
    let second = &all.programmes[1].1;
    assert_eq!((second.season, second.episode), (Some(2), Some(3)));
    assert_eq!(second.stop, None);
}

#[test]
fn the_language_of_the_interface_wins_and_otherwise_the_first() {
    let english = read_lang(FULL.as_bytes(), "en").unwrap().0;
    assert_eq!(english.programmes[0].1.title, "News");
    let german = read_lang(FULL.as_bytes(), "de").unwrap().0;
    assert_eq!(german.programmes[0].1.title, "News");
}

#[test]
fn dates_with_and_without_zone() {
    assert_eq!(parse_time("19700101000000 +0000"), Some(0));
    assert_eq!(parse_time("19700101010000 +0100"), Some(0));
    assert_eq!(parse_time("19691231230000 -0100"), Some(0));
    assert_eq!(parse_time("197001020000"), Some(86_400));
    assert_eq!(parse_time("20240229120000 +0000"), Some(1_709_208_000));
    for bad in [
        "",
        "2026",
        "20261301000000",
        "20261232000000",
        "yesterday",
        "20261223250000",
    ] {
        assert_eq!(parse_time(bad), None, "{bad}");
    }
}

#[test]
fn other_encodings_are_understood() {
    let mut xml = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><tv><programme start=\"202612232200\" channel=\"a\"><title>Ni\xf1os</title></programme></tv>".to_vec();
    let (all, _) = read_lang(&xml, "es").unwrap();
    assert_eq!(all.programmes[0].1.title, "Niños");
    xml.clear();
}

#[test]
fn invalid_programmes_are_dropped_and_reading_goes_on() {
    let (all, parsed) = read(
        r#"<tv>
        <programme start="nonsense" channel="a"><title>x</title></programme>
        <programme start="202612232200"><title>x</title></programme>
        <programme start="202612232200" channel="a"><title> </title></programme>
        <programme channel="a"><title>x</title></programme>
        <programme start="202612232200" channel="a"><title>Vale</title></programme>
        </tv>"#,
    )
    .unwrap();
    assert_eq!(all.programmes.len(), 1);
    assert_eq!(parsed.discarded, 4);
}

#[test]
fn a_cut_or_broken_file_keeps_what_was_read() {
    for tail in ["<programme start=\"2026", "</channel></tv>", ""] {
        let xml = format!(
            r#"<tv><programme start="202612232200" channel="a"><title>x</title></programme>{tail}"#
        );
        let (all, parsed) = read(&xml).unwrap();
        assert_eq!(all.programmes.len(), 1, "{tail}");
        assert!(parsed.truncated, "{tail}");
    }
}

#[test]
fn what_is_not_a_guide_is_said_so() {
    for text in [
        "",
        "hello",
        "<html><body/></html>",
        "#EXTM3U\n#EXTINF:-1,A\nhttp://x/a",
        "<rss></rss>",
    ] {
        assert_eq!(read(text).err(), Some(GuideError::NotAGuide), "{text}");
    }
    let late = format!("{}<tv></tv>", " ".repeat(70_000));
    assert_eq!(read(&late).err(), Some(GuideError::NotAGuide));
}

#[test]
fn limits_are_enforced() {
    let one = r#"<programme start="202612232200" channel="a"><title>x</title></programme>"#;
    let xml = format!("<tv>{one}{one}{one}</tv>");
    let mut all = All {
        limit: Some(2),
        ..All::default()
    };
    assert_eq!(
        parse_xmltv(&mut xml.as_bytes(), "es", MAX_BYTES, &mut all).err(),
        Some(GuideError::TooLarge)
    );
    assert_eq!(
        parse_xmltv(&mut xml.as_bytes(), "es", 100, &mut All::default()).err(),
        Some(GuideError::TooLarge)
    );
    let long = "ñ".repeat(MAX_DESCRIPTION_CHARS + 50);
    let xml = format!(
        r#"<tv><programme start="202612232200" channel="a"><title>x</title><desc>{long}</desc></programme></tv>"#
    );
    let (all, _) = read(&xml).unwrap();
    let kept = all.programmes[0].1.description.as_deref().unwrap();
    assert_eq!(kept.chars().count(), MAX_DESCRIPTION_CHARS);
}

#[test]
fn external_entities_are_not_resolved() {
    let xml = r#"<?xml version="1.0"?>
        <!DOCTYPE tv [<!ENTITY secret SYSTEM "file:///etc/hostname">]>
        <tv><programme start="202612232200" channel="a"><title>a&secret;b</title></programme></tv>"#;
    let (all, _) = read(xml).unwrap();
    assert_eq!(all.programmes[0].1.title, "ab");
}

fn programme(start: i64, stop: Option<i64>) -> Programme {
    Programme {
        start,
        stop,
        title: format!("at {start}"),
        ..Programme::default()
    }
}

fn spans(list: Vec<Programme>, now: i64) -> Vec<(i64, i64)> {
    settle(list, now)
        .into_iter()
        .map(|p| (p.start, p.stop.unwrap()))
        .collect()
}

#[test]
fn ends_are_completed_and_overlaps_cut() {
    let list = vec![
        programme(3000, Some(4000)),
        programme(1000, None),
        programme(2000, Some(3500)),
        programme(5000, Some(5000)),
        programme(6000, None),
    ];
    assert_eq!(spans(list, 0), [(1000, 2000), (2000, 3000), (3000, 4000)]);
}

#[test]
fn only_from_a_day_ago_to_a_week_ahead_is_kept() {
    let now = 10 * 86_400;
    let list = vec![
        programme(now - 2 * 86_400, Some(now - 86_400)),
        programme(now - 86_400 - 10, Some(now - 86_400 + 10)),
        programme(now + 7 * 86_400 - 1, Some(now + 7 * 86_400 + 100)),
        programme(now + 7 * 86_400, Some(now + 7 * 86_400 + 100)),
    ];
    let kept = spans(list, now);
    assert_eq!(kept.len(), 2, "{kept:?}");
}

proptest! {
    #[test]
    fn no_input_panics(bytes in proptest::collection::vec(any::<u8>(), 0..600)) {
        let _ = read_lang(&bytes, "es");
    }

    #[test]
    fn no_markup_panics(body in r#"(<|>|/|tv|programme|channel|title| |start=|"|&|;|#|x|1|\?|!|\[){0,60}"#) {
        let _ = read(&format!("<tv>{body}"));
        let _ = read(&body);
    }

    #[test]
    fn no_date_panics(text in "\\PC{0,30}") {
        let _ = parse_time(&text);
    }
}
