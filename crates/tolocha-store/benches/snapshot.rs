//! T063 — `snapshot_decode_50k`: decoding the cached snapshot of 50 000 channels (R-07 budget:
//! under 150 ms on the reference TV box).
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::fmt::Write;
use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};

fn playlist_50k() -> Vec<u8> {
    let mut s = String::from("#EXTM3U\n");
    for i in 0..50_000 {
        let _ = writeln!(
            s,
            "#EXTINF:-1 tvg-id=\"ch{i}.example\" tvg-logo=\"http://logo.example/{i}.png\" group-title=\"Grupo {}\",Canal {i} HD\nhttp://streams.example/live/{i}.ts",
            i % 250
        );
    }
    s.into_bytes()
}

fn snapshot_decode_50k(c: &mut Criterion) {
    let snapshot = tolocha_core::m3u::parse(&playlist_50k()).unwrap();
    let bytes = tolocha_store::snapshot::encode(&snapshot).unwrap();
    eprintln!("snapshot size: {} bytes", bytes.len());
    c.bench_function("snapshot_decode_50k", |b| {
        b.iter(|| tolocha_store::snapshot::decode(black_box(&bytes)).unwrap());
    });
}

criterion_group! { name = benches; config = Criterion::default().sample_size(10); targets = snapshot_decode_50k }
criterion_main!(benches);
