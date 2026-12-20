//! T031 — layout selection thresholds (docs/identidad-visual.md "Disposiciones").
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_ui::form_factor::{DESKTOP_MIN_WIDTH, FormFactor, detect};

#[test]
fn television_always_uses_the_tv_layout() {
    assert_eq!(detect(true, 400.0), FormFactor::Tv);
    assert_eq!(detect(true, 3840.0), FormFactor::Tv);
}

#[test]
fn width_threshold_between_desktop_and_compact() {
    assert_eq!(DESKTOP_MIN_WIDTH, 840.0);
    assert_eq!(detect(false, 840.0), FormFactor::Desktop);
    assert_eq!(detect(false, 839.9), FormFactor::Compact);
    assert_eq!(detect(false, 1920.0), FormFactor::Desktop);
    assert_eq!(detect(false, 360.0), FormFactor::Compact);
}

#[test]
fn rotation_recomputes_the_layout() {
    // A tablet: portrait 800 px wide, landscape 1280 px wide.
    assert_eq!(detect(false, 800.0), FormFactor::Compact);
    assert_eq!(detect(false, 1280.0), FormFactor::Desktop);
}
