//! T022 — name normalization and quality suffixes (data-model.md ChannelKey).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::normalize::{normalize_name, search_tokens, strip_quality_suffixes};

#[test]
fn removes_accents_and_lowercases() {
    assert_eq!(normalize_name("Antena 3 Andalucía"), "antena 3 andalucia");
    assert_eq!(normalize_name("CANAL SUR ÁNDALUCÍA"), "canal sur andalucia");
    assert_eq!(normalize_name("Ñandú TV"), "nandu tv");
}

#[test]
fn compatibility_forms_are_folded() {
    // NFKD folds full-width and ligature forms.
    assert_eq!(normalize_name("ＴＶＥ １"), "tve 1");
    assert_eq!(normalize_name("ﬁlm"), "film");
}

#[test]
fn punctuation_and_separators_become_single_spaces() {
    assert_eq!(normalize_name("  La 1 | HD -- (ES)  "), "la 1 hd es");
    assert_eq!(normalize_name("TV3.Cat_HD"), "tv3 cat hd");
    assert_eq!(normalize_name("\tA\u{00A0}B\n"), "a b");
}

#[test]
fn empty_and_symbol_only_names() {
    assert_eq!(normalize_name(""), "");
    assert_eq!(normalize_name("***"), "");
}

#[test]
fn strips_trailing_quality_suffixes_repeatedly() {
    assert_eq!(strip_quality_suffixes("la 1 hd"), "la 1");
    assert_eq!(strip_quality_suffixes("la 1 fhd hevc"), "la 1");
    assert_eq!(
        strip_quality_suffixes("movistar plus 1080p 50fps"),
        "movistar plus"
    );
    assert_eq!(strip_quality_suffixes("tve 4k"), "tve");
}

#[test]
fn only_whole_trailing_tokens_are_stripped() {
    assert_eq!(strip_quality_suffixes("hdtv news"), "hdtv news");
    assert_eq!(strip_quality_suffixes("hd news"), "hd news");
    assert_eq!(strip_quality_suffixes("canal sd hd"), "canal");
}

#[test]
fn keeps_last_token_if_everything_is_a_suffix() {
    assert_eq!(strip_quality_suffixes("hd"), "hd");
    assert_eq!(strip_quality_suffixes("4k uhd"), "4k");
}

#[test]
fn search_tokens_are_normalized_words() {
    assert_eq!(search_tokens("Telemadrid HD"), vec!["telemadrid", "hd"]);
    assert!(search_tokens("  --  ").is_empty());
}

#[test]
fn letters_without_lower_case_or_with_combining_lower_case() {
    // Found by proptest: U+1F150 is an upper-case letter with no lower-case mapping.
    assert_eq!(normalize_name("A🅐B"), "a b");
    // 'İ' lower-cases to "i" + U+0307 COMBINING DOT ABOVE.
    assert_eq!(normalize_name("İstanbul"), "istanbul");
}
