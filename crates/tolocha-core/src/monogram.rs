//! Fallback monograms for channels without a logo (FR-052; docs/identidad-visual.md).
//!
//! Same rules as TolochaRadio (`apps/web/src/lib/monogram.ts`): the same name gives the same
//! initials and tone in both apps.

use unicode_normalization::UnicodeNormalization;

/// Number of tones in `Theme.monogram-tones`.
pub const TONES: u32 = 8;

/// Words that do not give an initial ("Radio Nacional de España" → "RN").
const STOP_WORDS: &[&str] = &[
    "a", "al", "and", "de", "del", "el", "en", "la", "las", "lo", "los", "of", "the", "y", "&",
];

/// Separators between words, as in TolochaRadio.
fn is_separator(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '-' | '_' | '/' | '|' | '·' | '.' | ',' | ':' | ';' | '(' | ')' | '[' | ']'
        )
}

fn normalize_key(name: &str) -> String {
    let nfc: String = name.nfc().collect();
    nfc.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Stable tone (0–7): 32-bit FNV-1a over the UTF-16 code units of the normalized name.
pub fn tone(name: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for unit in normalize_key(name).encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash % TONES
}

/// Up to two upper-case initials (letter or digit) of the first significant words; empty when
/// the name has none.
pub fn initials(name: &str) -> String {
    let nfc: String = name.nfc().collect();
    let words: Vec<&str> = nfc.split(is_separator).filter(|w| !w.is_empty()).collect();
    let significant: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| !STOP_WORDS.contains(&w.to_lowercase().as_str()))
        .collect();
    let source = if significant.is_empty() {
        &words
    } else {
        &significant
    };
    let mut out = String::new();
    let mut count = 0;
    for word in source {
        if let Some(first) = word.chars().find(|c| c.is_alphanumeric()) {
            out.extend(first.to_uppercase());
            count += 1;
        }
        if count == 2 {
            break;
        }
    }
    out
}
