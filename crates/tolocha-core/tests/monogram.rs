use tolocha_core::monogram::{TONES, initials, tone};

#[test]
fn initials_skip_stop_words() {
    assert_eq!(initials("Radio Nacional de España"), "RN");
    assert_eq!(initials("La 1"), "1");
    assert_eq!(initials("Canal Sur Andalucía"), "CS");
    assert_eq!(initials("telemadrid"), "T");
}

#[test]
fn initials_fall_back_to_all_words_and_handle_separators() {
    assert_eq!(initials("The"), "T");
    assert_eq!(initials("cuatro-HD"), "CH");
    assert_eq!(initials("(24h) noticias"), "2N");
    assert_eq!(initials("ñandú tv"), "ÑT");
    assert_eq!(initials("…"), "");
    assert_eq!(initials(""), "");
}

#[test]
fn tone_is_stable_and_in_range() {
    for name in ["La 1", "Telemadrid", "Canal Sur", "", "ñ", "📺 Cine"] {
        let t = tone(name);
        assert!(t < TONES);
        assert_eq!(t, tone(name));
    }
}

#[test]
fn tone_ignores_case_and_spacing() {
    assert_eq!(tone("Canal  Sur"), tone("canal sur"));
    assert_eq!(tone("  Canal Sur "), tone("CANAL SUR"));
}

#[test]
fn tone_matches_tolocharadio_fnv1a() {
    // FNV-1a 32 of "a" is 0xe40c292c; 0xe40c292c % 8 == 4.
    assert_eq!(tone("A"), 0xe40c_292c % 8);
}

#[test]
fn tones_match_tolocharadio_reference_values() {
    // Computed with TolochaRadio's monogram.ts.
    let expected = [
        ("Telemadrid", 0),
        ("La 1", 1),
        ("Canal Sur Andalucía", 4),
        ("📺 Cine", 7),
        ("ñandú", 5),
    ];
    for (name, t) in expected {
        assert_eq!(tone(name), t, "{name}");
    }
}
