//! Specification 005: what another device sends must never make this one panic.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tolocha_sync::discovery::Announcement;
use tolocha_sync::wire::{Message, valid};

fuzz_target!(|data: &[u8]| {
    let _ = Announcement::decode(data);
    if let Ok(Message::Items { items, .. }) = serde_json::from_slice::<Message>(data) {
        let _ = items.iter().filter(|i| valid(i)).count();
    }
});
