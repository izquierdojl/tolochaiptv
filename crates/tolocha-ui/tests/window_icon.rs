//! The window carries the emblem (FR-053). Without it Windows shows no icon in the title bar:
//! winit registers its window class with none.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tolocha_ui::AppWindow;

#[test]
fn the_window_has_an_icon() {
    i_slint_backend_testing::init_no_event_loop();
    let app = AppWindow::new().unwrap();
    assert!(app.get_icon_width() > 0);
}
