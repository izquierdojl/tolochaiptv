//! TolochaIPTV persistence: SQLite, playlist snapshots, logo cache and secrets.
#![forbid(unsafe_code)]

pub mod backup;
pub mod changes;
pub mod db;
pub mod guide;
pub mod logos;
mod marks;
pub mod secrets;
pub mod snapshot;
pub mod store;
