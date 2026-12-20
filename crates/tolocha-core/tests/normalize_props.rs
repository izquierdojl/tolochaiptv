//! T024 — property tests for normalization.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use tolocha_core::normalize::{normalize_name, strip_quality_suffixes};
use unicode_normalization::char::is_combining_mark;

proptest! {
    #[test]
    fn never_panics_and_is_idempotent(s in any::<String>()) {
        let once = normalize_name(&s);
        prop_assert_eq!(normalize_name(&once), once.clone());
        let stripped = strip_quality_suffixes(&once);
        prop_assert_eq!(strip_quality_suffixes(stripped), stripped);
    }

    #[test]
    fn output_is_clean(s in any::<String>()) {
        let out = normalize_name(&s);
        prop_assert!(!out.chars().any(is_combining_mark));
        prop_assert!(!out.chars().any(char::is_uppercase));
        prop_assert!(!out.starts_with(' ') && !out.ends_with(' ') && !out.contains("  "));
    }

    #[test]
    fn stripping_never_empties_a_non_empty_name(s in "[a-z0-9 ]{1,40}") {
        let n = normalize_name(&s);
        if !n.is_empty() {
            prop_assert!(!strip_quality_suffixes(&n).is_empty());
        }
    }
}
