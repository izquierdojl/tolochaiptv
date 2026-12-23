//! T041 — tolerant M3U parser, per fixture (contracts/m3u-grammar.md).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
use common::*;
use tolocha_core::m3u::parse;
use tolocha_core::model::{LoadError, StreamProtocol};

#[test]
fn basic_attributes_groups_and_protocols() {
    let s = parse_fixture("basic.m3u");
    assert_eq!(counts(&s), (4, 0, 0));
    assert_eq!(
        s.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
        ["Generalistas", "Deportes", ""]
    );
    let la1 = by_name(&s, "La 1 HD");
    assert_eq!(la1.tvg_id.as_deref(), Some("la1.es"));
    assert_eq!(la1.logo.as_deref(), Some("http://img.example/la1.png"));
    assert_eq!(la1.number, 1);
    assert_eq!(la1.protocol, StreamProtocol::Hls);
    assert_eq!(la1.url.expose(), "http://streams.example/la1.m3u8");
    assert_eq!(by_name(&s, "La 2").protocol, StreamProtocol::MpegTs);
    let tdp = by_name(&s, "Teledeporte");
    assert_eq!(tdp.protocol, StreamProtocol::Http);
    assert_eq!(tdp.logo, None, "non-http logos are dropped");
    assert_eq!(group_of(&s, by_name(&s, "Canal sin grupo")), "");
    assert!(s.groups[2].is_ungrouped());
}

#[test]
fn channels_are_ordered_by_group_and_ranges_match() {
    let s = parse_fixture("empty_groups.m3u");
    // "" (from group-title="") appears first, then Z; "Suelto" joins the ungrouped group.
    assert_eq!(names(&s), ["Vacío", "Suelto", "Zeta"]);
    for (gi, g) in s.groups.iter().enumerate() {
        for i in g.channel_range.clone() {
            assert_eq!(s.channels[i as usize].group as usize, gi);
        }
    }
    for (i, c) in s.channels.iter().enumerate() {
        assert_eq!(c.index as usize, i);
    }
}

#[test]
fn bom_and_every_line_ending() {
    let s = parse_fixture("bom_crlf.m3u");
    assert_eq!(counts(&s), (2, 0, 0));
    assert_eq!(names(&s), ["24h", "Euronews"]);
    assert_eq!(
        by_name(&s, "Euronews").url.expose(),
        "http://s.example/euronews"
    );
}

#[test]
fn windows_1252_fallback() {
    let s = parse_fixture("latin1.m3u");
    assert_eq!(names(&s), ["Canal Sur Andalucía", "Aragón TV"]);
    assert_eq!(group_of(&s, by_name(&s, "Aragón TV")), "Aragón");
}

#[test]
fn mixed_encoding_is_decoded_per_line() {
    let s = parse_fixture("mixed_encoding.m3u");
    assert_eq!(counts(&s).0, 3);
    assert_eq!(group_of(&s, by_name(&s, "Telemadrid")), "España");
    assert_eq!(group_of(&s, by_name(&s, "Canal España")), "España");
    assert_eq!(
        s.groups.len(),
        2,
        "both spellings of España are the same group"
    );
    assert!(s.channels.iter().any(|c| c.name.starts_with("Raro")));
}

#[test]
fn unquoted_single_quoted_and_case_insensitive_keys() {
    let s = parse_fixture("unquoted_attrs.m3u");
    let cuatro = by_name(&s, "Cuatro");
    assert_eq!(cuatro.tvg_id.as_deref(), Some("cuatro.es"));
    assert_eq!(cuatro.number, 4);
    assert_eq!(group_of(&s, cuatro), "Entretenimiento");
    let t5 = by_name(&s, "Telecinco");
    assert_eq!(t5.tvg_id.as_deref(), Some("tele5.es"));
    assert_eq!(t5.group, cuatro.group);
}

#[test]
fn unclosed_quotes_do_not_drop_entries() {
    let s = parse_fixture("unclosed_quotes.m3u");
    assert_eq!(counts(&s), (2, 0, 0));
    assert_eq!(names(&s).len(), 2);
    assert!(
        s.channels
            .iter()
            .any(|c| c.url.expose() == "http://s.example/cine1")
    );
    assert!(s.channels.iter().any(|c| c.name == "Cine Dos"));
}

#[test]
fn commas_inside_quoted_attributes() {
    let s = parse_fixture("comma_in_attrs.m3u");
    let c = &s.channels[0];
    assert_eq!(c.name, "Noticias, 24 horas");
    assert_eq!(group_of(&s, c), "Info, Actualidad");
}

#[test]
fn extvlcopt_overrides_attributes() {
    let s = parse_fixture("extvlcopt.m3u");
    let p = by_name(&s, "Con cabeceras");
    assert_eq!(p.user_agent.as_deref(), Some("VlcUA/2"));
    assert_eq!(p.referrer.as_deref(), Some("http://ref.example/"));
    let a = by_name(&s, "Solo atributos");
    assert_eq!(a.user_agent.as_deref(), Some("OnlyAttr/3"));
    assert_eq!(a.referrer.as_deref(), Some("http://r2.example/"));
    let plain = by_name(&s, "Sin cabeceras");
    assert_eq!(
        (plain.user_agent.as_deref(), plain.referrer.as_deref()),
        (None, None)
    );
}

#[test]
fn extgrp_is_used_only_without_group_title() {
    let s = parse_fixture("extgrp.m3u");
    assert_eq!(group_of(&s, by_name(&s, "Uno")), "Música");
    assert_eq!(group_of(&s, by_name(&s, "Dos")), "Prioritario");
}

#[test]
fn entries_without_url_or_title_are_skipped() {
    let s = parse_fixture("missing_urls.m3u");
    // Skipped: "Sin URL 1", "Relativa" (no scheme), "Título vacío tras esta",
    // the empty title, and "Al final sin URL".
    assert_eq!(counts(&s), (1, 5, 0));
    assert_eq!(names(&s), ["Con URL"]);
}

#[test]
fn duplicates_in_the_same_group_keep_the_first() {
    let s = parse_fixture("duplicates.m3u");
    assert_eq!(counts(&s), (3, 0, 1));
}

#[test]
fn unsupported_schemes_are_loaded_but_marked() {
    let s = parse_fixture("unsupported_schemes.m3u");
    assert_eq!(counts(&s).0, 4);
    assert_eq!(
        by_name(&s, "RTMP").protocol,
        StreamProtocol::Unsupported("rtmp".into())
    );
    assert_eq!(
        by_name(&s, "UDP").protocol,
        StreamProtocol::Unsupported("udp".into())
    );
    assert_eq!(
        by_name(&s, "RTSP").protocol,
        StreamProtocol::Unsupported("rtsp".into())
    );
    assert_eq!(by_name(&s, "HLS").protocol, StreamProtocol::Hls);
}

#[test]
fn no_header_and_bare_urls() {
    let s = parse_fixture("no_header.m3u");
    assert_eq!(counts(&s), (2, 0, 0));
    let bare = s
        .channels
        .iter()
        .find(|c| c.url.expose().contains("Bare"))
        .unwrap();
    assert_eq!(bare.name, "Bare Channel.ts");
    assert_eq!(group_of(&s, bare), "");
}

#[test]
fn html_is_rejected() {
    assert_eq!(
        parse(&fixture("html_page.m3u")),
        Err(LoadError::NotM3u {
            looks_like_stream: false
        })
    );
}

#[test]
fn binary_is_rejected() {
    let bytes: Vec<u8> = (0..4096u32).map(|i| (i % 32) as u8).collect();
    assert_eq!(
        parse(&bytes),
        Err(LoadError::NotM3u {
            looks_like_stream: false
        })
    );
}

#[test]
fn hls_master_is_rejected_as_a_stream() {
    assert_eq!(
        parse(&fixture("hls_master.m3u8")),
        Err(LoadError::NotM3u {
            looks_like_stream: true
        })
    );
}

#[test]
fn empty_playlist_is_rejected() {
    assert_eq!(parse(&fixture("empty.m3u")), Err(LoadError::Empty));
    assert_eq!(parse(b""), Err(LoadError::Empty));
}

#[test]
fn real_sample() {
    let s = parse_fixture("real_sample_anon.m3u");
    assert_eq!(counts(&s), (6, 0, 0));
    let dazn = s
        .channels
        .iter()
        .filter(|c| c.tvg_id.as_deref() == Some("dazn1.es"))
        .count();
    assert_eq!(dazn, 2);
    // tvg-chno 101 is repeated, so neither channel uses it.
    assert!(s.channels.iter().all(|c| c.number == c.index + 1));
}

#[test]
fn numbers_use_unique_positive_chno() {
    let s = parse(b"#EXTM3U\n#EXTINF:-1 tvg-chno=\"7\",A\nhttp://x/a\n#EXTINF:-1 tvg-chno=\"0\",B\nhttp://x/b\n#EXTINF:-1 channel-number=\"9\",C\nhttp://x/c\n").unwrap();
    assert_eq!(by_name(&s, "A").number, 7);
    assert_eq!(by_name(&s, "B").number, 2);
    assert_eq!(by_name(&s, "C").number, 9);
    assert_eq!(s.by_number.get(&7), Some(&by_name(&s, "A").index));
}

#[test]
fn tvg_name_backs_an_empty_title() {
    let s = parse(b"#EXTINF:-1 tvg-name=\"Respaldo\",\nhttp://x/a\n").unwrap();
    assert_eq!(names(&s), ["Respaldo"]);
}

#[test]
fn search_key_is_normalized() {
    let s = parse(b"#EXTINF:-1,Telev\xc3\xadsi\xc3\xb3n Espa\xc3\xb1ola HD\nhttp://x/a\n").unwrap();
    assert_eq!(s.channels[0].search_key, "television espanola hd");
}

/// Specification 005: the guide a playlist declares in its header (research.md R-60).
#[test]
fn the_declared_guide_is_read_from_the_header() {
    let guide_of = |header: &str| {
        let mut parser = tolocha_core::m3u::M3uParser::new();
        parser.feed(format!("{header}\n#EXTINF:-1,A\nhttp://x/a\n").as_bytes());
        let guide = parser.guide_url().map(str::to_owned);
        parser.finish().unwrap();
        guide
    };
    let url = Some("http://g.example/x.xml.gz".to_owned());
    assert_eq!(
        guide_of("#EXTM3U x-tvg-url=\"http://g.example/x.xml.gz\""),
        url
    );
    assert_eq!(
        guide_of("#extm3u URL-TVG=\"http://g.example/x.xml.gz,http://g.example/y.xml\""),
        url
    );
    assert_eq!(
        guide_of("\u{feff}#EXTM3U tvg-shift=1 url-tvg=http://g.example/x.xml.gz"),
        url
    );
    for none in [
        "#EXTM3U",
        "#EXTM3U x-tvg-url=\"\"",
        "#EXTM3U x-tvg-url=\"file:///etc/passwd\"",
        "#EXTM3U x-tvg-url=\"ftp://g.example/x.xml\"",
    ] {
        assert_eq!(guide_of(none), None, "{none}");
    }
}
