//! T064 — the M3U parser must never panic, whole or fed in arbitrary chunks (constitution IV).
#![no_main]

use libfuzzer_sys::fuzz_target;
use tolocha_core::m3u::{M3uParser, parse};

fuzz_target!(|data: &[u8]| {
    let whole = parse(data);
    // The first byte picks a chunk size; the result must not depend on it.
    let size = usize::from(data.first().copied().unwrap_or(1)).max(1);
    let mut parser = M3uParser::new();
    for chunk in data.chunks(size) {
        parser.feed(chunk);
    }
    assert_eq!(parser.finish(), whole);
});
