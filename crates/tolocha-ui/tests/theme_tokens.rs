//! T030 — colors live only in theme.slint, and the documented contrast ratios hold
//! (docs/identidad-visual.md; constitution X).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn ui_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("ui")
}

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

/// `#rgb`, `#rrggbb` or `#rrggbbaa` outside comments and strings.
fn color_literals(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in source.lines() {
        let code = line.split("//").next().unwrap_or_default();
        let mut in_string = false;
        let chars: Vec<char> = code.chars().collect();
        for (i, &c) in chars.iter().enumerate() {
            if c == '"' {
                in_string = !in_string;
            } else if c == '#' && !in_string {
                let hex: String = chars[i + 1..]
                    .iter()
                    .take_while(|c| c.is_ascii_hexdigit())
                    .collect();
                if [3, 6, 8].contains(&hex.len()) {
                    found.push(format!("#{hex}"));
                }
            }
        }
        if code.contains("rgb(") || code.contains("rgba(") || code.contains("hsv(") {
            found.push(line.trim().to_owned());
        }
    }
    found
}

#[test]
fn no_color_literals_outside_the_theme() {
    let mut files = Vec::new();
    slint_files(&ui_dir(), &mut files);
    assert!(files.len() > 1);
    for file in files.iter().filter(|f| !f.ends_with("theme.slint")) {
        let literals = color_literals(&std::fs::read_to_string(file).unwrap());
        assert!(
            literals.is_empty(),
            "{} has color literals: {literals:?}",
            file.display()
        );
    }
}

/// Resolves `out property <color> name: #hex | other-name;` declarations.
fn theme_colors() -> HashMap<String, [u8; 3]> {
    let source = std::fs::read_to_string(ui_dir().join("theme.slint")).unwrap();
    let mut raw: HashMap<String, String> = HashMap::new();
    for line in source.lines() {
        let line = line.split("//").next().unwrap().trim();
        if let Some(rest) = line.strip_prefix("out property <color> ") {
            let (name, value) = rest.trim_end_matches(';').split_once(':').unwrap();
            raw.insert(name.trim().to_owned(), value.trim().to_owned());
        }
    }
    let resolve = |mut v: String| {
        while let Some(next) = raw.get(&v) {
            v = next.clone();
        }
        let hex = v
            .strip_prefix('#')
            .unwrap_or_else(|| panic!("unresolved {v}"));
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
        [byte(0), byte(2), byte(4)]
    };
    raw.keys()
        .map(|k| (k.clone(), resolve(raw[k].clone())))
        .collect()
}

fn luminance([r, g, b]: [u8; 3]) -> f64 {
    let lin = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[test]
fn documented_contrasts_hold() {
    let c = theme_colors();
    // (text, background, documented ratio)
    let pairs = [
        ("foreground", "surface", 15.6),
        ("muted", "surface-raised", 6.2),
        ("brand", "surface-raised", 8.0),
        ("on-brand", "brand", 7.9),
        ("focus-ring", "focus-fill", 5.5),
        ("foreground", "focus-fill", 10.0),
        ("success", "surface-raised", 9.5),
        ("danger-text", "surface-raised", 6.6),
    ];
    for (fg, bg, documented) in pairs {
        let ratio = contrast(c[fg], c[bg]);
        assert!(ratio >= 4.5, "{fg} on {bg}: {ratio:.2} < 4.5");
        assert!(
            (ratio - documented).abs() < 0.15,
            "{fg} on {bg}: {ratio:.2}, documented {documented}"
        );
    }
}

#[test]
fn monogram_text_is_readable_on_every_tone() {
    let source = std::fs::read_to_string(ui_dir().join("theme.slint")).unwrap();
    let tones_line = source
        .lines()
        .find(|l| l.contains("monogram-tones"))
        .unwrap();
    let tones = color_literals(tones_line);
    assert_eq!(tones.len(), 8);
    let text = theme_colors()["monogram-text"];
    for tone in tones {
        let byte = |i: usize| u8::from_str_radix(&tone[1 + i..3 + i], 16).unwrap();
        let ratio = contrast(text, [byte(0), byte(2), byte(4)]);
        assert!(ratio >= 5.8 - 0.05, "{tone}: {ratio:.2}");
    }
}

#[test]
fn the_detector_catches_literals() {
    assert_eq!(
        color_literals("background: #08100b; // #ffffff"),
        ["#08100b"]
    );
    assert!(color_literals("text: \"#1 channel\";").is_empty());
    assert_eq!(color_literals("x: rgb(1, 2, 3);").len(), 1);
}
