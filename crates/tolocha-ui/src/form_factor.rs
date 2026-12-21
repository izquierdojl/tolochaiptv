//! Layout selection (docs/identidad-visual.md "Disposiciones"): TV when Android reports a
//! television UI mode, Desktop from 840 logical px wide, Compact below. Recomputed on every
//! resize or rotation.

pub use crate::generated::FormFactor;

/// Minimum logical width of the two-column desktop layout.
pub const DESKTOP_MIN_WIDTH: f32 = 840.0;

pub fn detect(is_television: bool, logical_width: f32) -> FormFactor {
    if is_television {
        FormFactor::Tv
    } else if logical_width >= DESKTOP_MIN_WIDTH {
        FormFactor::Desktop
    } else {
        FormFactor::Compact
    }
}
