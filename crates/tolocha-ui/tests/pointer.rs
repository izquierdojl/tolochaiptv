//! The pointer hides while it rests over the video (FR-034).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use slint::platform::WindowEvent;
use slint::{ComponentHandle, LogicalPosition};
use tolocha_ui::{AppState, AppWindow, PlayerBridge, PointerBridge, Screen};

fn wait(ms: u64) {
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(ms));
    slint::platform::update_timers_and_animations();
}

fn move_to(app: &AppWindow, x: f32, y: f32) {
    app.window().dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(x, y),
    });
    wait(1);
}

#[test]
fn the_pointer_hides_over_the_video_and_comes_back() {
    i_slint_backend_testing::init_no_event_loop();
    let app = AppWindow::new().unwrap();
    tolocha_ui::pointer::connect(&app);
    let moves = Rc::new(Cell::new(0));
    let count = Rc::clone(&moves);
    app.global::<PlayerBridge>()
        .on_pointer_moved(move || count.set(count.get() + 1));
    app.show().unwrap();
    let idle = || app.global::<PointerBridge>().get_idle();

    move_to(&app, 300.0, 200.0);
    wait(5000);
    assert!(!idle(), "never outside the player");

    // The channel opens with a click and the pointer is not touched again.
    app.global::<AppState>().set_screen(Screen::Player);
    wait(1);
    wait(2000);
    assert!(!idle());
    wait(1500);
    assert!(idle());
    wait(100);
    assert_eq!(moves.get(), 0, "hiding it does not open the panel");

    move_to(&app, 310.0, 200.0);
    assert!(!idle());
    assert_eq!(moves.get(), 1);
    wait(2000);
    move_to(&app, 320.0, 200.0);
    wait(2000);
    assert!(!idle(), "each move starts the wait again");
    wait(1500);
    assert!(idle());

    app.global::<AppState>().set_screen(Screen::Browse);
    wait(1);
    assert!(!idle(), "back in the list");
}
