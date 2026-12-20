//! T063 — `parse_50k`: parsing 50 000 channels must stay under 500 ms (constitution I).
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::hint::black_box;
use std::process::Command;

use criterion::{Criterion, criterion_group, criterion_main};

fn fixture_50k() -> Vec<u8> {
    // Same deterministic content as `examples/gen_fixture.rs`.
    let out = Command::new(env!("CARGO"))
        .args([
            "run",
            "-q",
            "--release",
            "-p",
            "tolocha-core",
            "--example",
            "gen_fixture",
            "--",
            "50000",
        ])
        .output()
        .expect("run gen_fixture");
    assert!(out.status.success());
    out.stdout
}

fn parse_50k(c: &mut Criterion) {
    let bytes = fixture_50k();
    c.bench_function("parse_50k", |b| {
        b.iter(|| tolocha_core::m3u::parse(black_box(&bytes)).unwrap())
    });
}

criterion_group! { name = benches; config = Criterion::default().sample_size(10); targets = parse_50k }
criterion_main!(benches);
