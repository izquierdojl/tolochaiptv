//! The pointer over the video (FR-034). The window decides when it rests (`ui/app.slint`); Slint
//! only changes the cursor on a pointer event, so one is sent at the same place.

use slint::platform::WindowEvent;
use slint::{ComponentHandle, LogicalPosition, Timer};

use crate::{AppWindow, PointerBridge};

/// Connects the refresh of the cursor. A touch screen has none, and a move there would be a touch.
pub fn connect(app: &AppWindow) {
    if cfg!(target_os = "android") {
        return;
    }
    let weak = app.as_weak();
    app.global::<PointerBridge>().on_refresh(move || {
        let weak = weak.clone();
        // Not from inside the event or timer that asked for it.
        Timer::single_shot(std::time::Duration::ZERO, move || {
            let Some(app) = weak.upgrade() else {
                return;
            };
            let bridge = app.global::<PointerBridge>();
            let position = LogicalPosition::new(bridge.get_x(), bridge.get_y());
            bridge.set_refreshing(true);
            app.window()
                .dispatch_event(WindowEvent::PointerMoved { position });
            bridge.set_refreshing(false);
        });
    });
}
