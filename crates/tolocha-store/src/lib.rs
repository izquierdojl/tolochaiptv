//! TolochaIPTV persistence: SQLite, playlist snapshots, logo cache and secrets.
#![forbid(unsafe_code)]

pub mod db;
pub mod logos;
pub mod secrets;
pub mod snapshot;
pub mod store;
