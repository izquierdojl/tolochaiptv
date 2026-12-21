//! Every `@tr()` string of the UI has a Spanish and an English entry with the right context
//! (the enclosing component), so no text falls back silently (research.md R-11; FR-036).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;
use std::path::{Path, PathBuf};

fn slint_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            slint_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "slint") {
            out.push(path);
        }
    }
}

/// Reads a string literal starting at `s[0] == '"'`; returns it unescaped and its length.
fn literal(s: &str) -> (String, usize) {
    let mut out = String::new();
    let mut chars = s.char_indices().skip(1);
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                if let Some((_, n)) = chars.next() {
                    out.push(n);
                }
            }
            '"' => return (out, i + 1),
            _ => out.push(c),
        }
    }
    panic!("unterminated string: {s}");
}

/// (context, msgid) of every `@tr("…")` in the UI sources.
fn ui_strings() -> HashSet<(String, String)> {
    let mut files = Vec::new();
    slint_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("ui"),
        &mut files,
    );
    let mut found = HashSet::new();
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        let mut component = String::new();
        for line in source.lines() {
            let code = line.trim_start();
            for prefix in ["export component ", "component "] {
                if let Some(rest) = code.strip_prefix(prefix) {
                    component = rest.split_whitespace().next().unwrap().to_owned();
                }
            }
            let mut rest = line;
            while let Some(at) = rest.find("@tr(\"") {
                let (msgid, len) = literal(&rest[at + 4..]);
                found.insert((component.clone(), msgid));
                rest = &rest[at + 4 + len..];
            }
        }
    }
    found
}

/// (msgctxt, msgid) pairs with a non-empty translation.
fn po_entries(lang: &str) -> HashSet<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("i18n/{lang}/LC_MESSAGES/tolocha-ui.po"));
    let source = std::fs::read_to_string(path).unwrap();
    let mut entries = HashSet::new();
    let (mut ctx, mut id) = (String::new(), None::<String>);
    for line in source.lines() {
        if let Some(rest) = line.strip_prefix("msgctxt ") {
            ctx = literal(rest).0;
        } else if let Some(rest) = line.strip_prefix("msgid ") {
            id = Some(literal(rest).0);
        } else if let Some(rest) = line
            .strip_prefix("msgstr ")
            .or_else(|| line.strip_prefix("msgstr[0] "))
            && let Some(id) = id.take()
            && !id.is_empty()
            && !literal(rest).0.is_empty()
        {
            entries.insert((ctx.clone(), id));
        }
    }
    entries
}

#[test]
fn every_ui_string_is_translated() {
    let strings = ui_strings();
    assert!(strings.len() > 20, "found only {} strings", strings.len());
    for lang in ["es", "en"] {
        let po = po_entries(lang);
        let mut missing: Vec<_> = strings.difference(&po).collect();
        missing.sort();
        assert!(missing.is_empty(), "{lang}: missing {missing:#?}");
    }
}
