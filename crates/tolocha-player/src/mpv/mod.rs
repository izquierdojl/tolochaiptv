//! libmpv implementation (research.md R-04). This module is the only code of the crate allowed
//! to use `unsafe` (constitution II): every block carries a `// SAFETY:` comment. No libmpv type
//! leaves this module.
#![allow(unsafe_code)]

mod engine;
mod ffi;
mod surface;

pub use engine::MpvEngine;
pub use surface::MpvVideoSurface;
