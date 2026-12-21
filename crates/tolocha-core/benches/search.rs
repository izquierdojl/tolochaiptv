//! T086 — `search_query_50k`: one keystroke over 50 000 channels must stay under 100 ms
//! (SC-005). Measures a prefix query and a typo query, the slowest kind.
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::hint::black_box;
use std::process::Command;
use std::sync::Arc;

use criterion::{Criterion, criterion_group, criterion_main};
use tolocha_core::ports::CancelToken;
use tolocha_core::search::{Scope, SearchIndex};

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

fn search_query_50k(c: &mut Criterion) {
    let snapshot = Arc::new(tolocha_core::m3u::parse(&fixture_50k()).unwrap());
    let index = SearchIndex::build(Arc::clone(&snapshot));
    let hidden = vec![false; snapshot.groups.len()];
    let cancel = CancelToken::new();
    let name = snapshot.channels[snapshot.channels.len() / 2].name.clone();
    let prefix: String = name.chars().take(5).collect();
    let mut typo: Vec<char> = name.chars().collect();
    if let Some(c) = typo.get_mut(2) {
        *c = 'x';
    }
    let typo: String = typo.into_iter().collect();

    c.bench_function("search_query_50k", |b| {
        b.iter(|| {
            index
                .query(black_box(&prefix), Scope::All, &hidden, &cancel)
                .unwrap()
        })
    });
    c.bench_function("search_query_50k_typo", |b| {
        b.iter(|| {
            index
                .query(black_box(&typo), Scope::All, &hidden, &cancel)
                .unwrap()
        })
    });
}

criterion_group! { name = benches; config = Criterion::default().sample_size(10); targets = search_query_50k }
criterion_main!(benches);
