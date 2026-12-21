//! T094 — `reconcile_50k`: after a refresh, every stored key (favorites, history, worst case:
//! all 50 000 channels) is looked up in the new snapshot (FR-034, SC-010).
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::hint::black_box;
use std::process::Command;

use criterion::{Criterion, criterion_group, criterion_main};
use tolocha_core::identity::{ChannelKey, resolve};

fn fixture_50k() -> Vec<u8> {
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

fn reconcile_50k(c: &mut Criterion) {
    let fixture = fixture_50k();
    let before = tolocha_core::m3u::parse(&fixture).unwrap();
    // Same channels with other URLs: what a provider rotating tokens produces.
    let refreshed = String::from_utf8_lossy(&fixture).replace("http://", "https://");
    let after = tolocha_core::m3u::parse(refreshed.as_bytes()).unwrap();
    let keys: Vec<ChannelKey> = before.channels.iter().map(|c| c.key.clone()).collect();
    assert!(keys.iter().all(|k| resolve(&after, k).is_some()));

    c.bench_function("reconcile_50k", |b| {
        b.iter(|| {
            keys.iter()
                .filter(|k| resolve(black_box(&after), k).is_some())
                .count()
        });
    });
}

criterion_group!(benches, reconcile_50k);
criterion_main!(benches);
