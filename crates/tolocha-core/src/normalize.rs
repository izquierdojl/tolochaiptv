//! Name normalization for identity and search (data-model.md ChannelKey; research.md R-08).

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Quality suffixes removed from the end of a normalized name, as whole tokens, repeatedly.
pub const QUALITY_SUFFIXES: &[&str] = &[
    "hd", "fhd", "uhd", "sd", "4k", "8k", "hevc", "h265", "1080p", "1080i", "720p", "576p", "576i",
    "480p", "50fps", "60fps",
];

/// NFKD, combining marks removed, lowercase, every non-alphanumeric character turned into a
/// separator, separators collapsed to one space, trimmed.
pub fn normalize_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut pending_space = false;
    for c in name.nfkd().filter(|c| !is_combining_mark(*c)) {
        // Lower-casing can yield combining marks ('İ' → "i\u{307}") and some letters have no
        // lower-case form ('🅐'); both are dropped so the result is caseless and idempotent.
        let mut kept = false;
        let lowered = c.to_lowercase().nfkd();
        for l in
            lowered.filter(|l| l.is_alphanumeric() && !l.is_uppercase() && !is_combining_mark(*l))
        {
            if !kept && pending_space && !out.is_empty() {
                out.push(' ');
            }
            kept = true;
            pending_space = false;
            out.push(l);
        }
        if !kept {
            pending_space = true;
        }
    }
    out
}

/// Removes trailing quality suffixes from an already normalized name. If every token is a
/// suffix, the first one is kept so the name never becomes empty.
pub fn strip_quality_suffixes(normalized: &str) -> &str {
    let mut end = normalized.len();
    loop {
        let head = &normalized[..end];
        let Some((rest, last)) = head.rsplit_once(' ') else {
            return head;
        };
        if QUALITY_SUFFIXES.contains(&last) {
            end = rest.len();
        } else {
            return head;
        }
    }
}

/// The normalized words of a name, used to build the search index.
pub fn search_tokens(name: &str) -> Vec<String> {
    normalize_name(name)
        .split(' ')
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}
