//! Writes a deterministic playlist with N channels (default 50 000) to stdout, for benchmarks
//! and size tests: `cargo run -p tolocha-core --example gen_fixture -- 50000 > huge_50k.m3u`.

use std::io::{self, BufWriter, Write};

fn main() -> io::Result<()> {
    let count: u32 = std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(50_000);
    let mut out = BufWriter::new(io::stdout().lock());
    write_playlist(&mut out, count)?;
    out.flush()
}

/// Deterministic content: 250 groups, names with accents and quality suffixes, mixed protocols.
fn write_playlist(out: &mut impl Write, count: u32) -> io::Result<()> {
    const WORDS: [&str; 8] = [
        "Canal",
        "Televisión",
        "Deportes",
        "Noticias",
        "Cine",
        "Música",
        "Niños",
        "Documentales",
    ];
    const SUFFIX: [&str; 4] = ["", " HD", " FHD", " 4K"];
    writeln!(out, "#EXTM3U")?;
    for i in 0..count {
        let group = i % 250;
        let word = WORDS[(i % 8) as usize];
        let suffix = SUFFIX[(i % 4) as usize];
        let ext = if i % 3 == 0 { "m3u8" } else { "ts" };
        writeln!(
            out,
            "#EXTINF:-1 tvg-id=\"ch{i}.example\" tvg-logo=\"http://logo.example/{i}.png\" \
             group-title=\"Grupo {group} · {word}\",{word} {i}{suffix}"
        )?;
        writeln!(out, "http://streams.example/live/{i}.{ext}")?;
    }
    Ok(())
}
