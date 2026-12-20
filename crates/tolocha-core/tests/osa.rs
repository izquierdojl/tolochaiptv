//! T079 — bounded optimal string alignment distance (research.md R-08).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_core::search::osa::osa_within;

fn d(a: &str, b: &str, k: usize) -> Option<usize> {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    osa_within(&a, &b, k)
}

#[test]
fn equal_strings_are_at_zero() {
    assert_eq!(d("telemadrid", "telemadrid", 0), Some(0));
    assert_eq!(d("", "", 1), Some(0));
}

#[test]
fn single_edits_within_k1() {
    assert_eq!(d("telemafrid", "telemadrid", 1), Some(1), "substitution");
    assert_eq!(d("telemadri", "telemadrid", 1), Some(1), "deletion");
    assert_eq!(d("tellemadrid", "telemadrid", 1), Some(1), "insertion");
    assert_eq!(d("telemdarid", "telemadrid", 1), Some(1), "transposition");
}

#[test]
fn two_edits_need_k2() {
    assert_eq!(d("telemafrud", "telemadrid", 1), None);
    assert_eq!(d("telemafrud", "telemadrid", 2), Some(2));
    assert_eq!(d("andaulcia", "andalucia", 1), Some(1), "one adjacent swap");
    assert_eq!(
        d("andaulcai", "andalucia", 2),
        Some(2),
        "two adjacent swaps"
    );
}

#[test]
fn early_exit_and_length_filter() {
    assert_eq!(d("abcdefgh", "zzzzzzzz", 2), None);
    assert_eq!(d("abc", "abcdef", 2), None, "length differs by more than k");
    assert_eq!(d("abc", "abcde", 2), Some(2));
}

#[test]
fn works_on_non_ascii() {
    assert_eq!(d("ñandu", "nandu", 1), Some(1));
}
