//! TolochaIPTV core: domain model, M3U parser, identity, search and playback logic.
//!
//! This crate has no UI, video, network or storage dependencies (constitution, principle III):
//! infrastructure is reached through the traits in [`ports`].
#![forbid(unsafe_code)]

pub mod favorites;
pub mod guide;
pub mod history;
pub mod identity;
pub mod library;
pub mod m3u;
pub mod model;
pub mod monogram;
pub mod navigator;
pub mod normalize;
pub mod playback;
pub mod ports;
pub mod progress;
pub mod redact;
pub mod refresh;
pub mod release;
pub mod search;
pub mod snapshot;
pub mod sync;
#[cfg(feature = "testing")]
pub mod testing;
pub mod timeshift;
pub mod tracks;
pub mod video;
