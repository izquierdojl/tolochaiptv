//! Key delivery through the root `capture-key-pressed` (research.md R-03): navigation keys
//! reach Rust before a focused text field, and keys Rust rejects are typed into the field.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::RefCell;
use std::rc::Rc;

use slint::ComponentHandle;
use slint::platform::{Key, WindowEvent};
use tolocha_ui::{AppState, AppWindow, FormBridge, FormField, Screen};

fn press(app: &AppWindow, text: impl Into<slint::SharedString>) {
    let text = text.into();
    app.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    slint::platform::update_timers_and_animations();
}

#[test]
fn navigation_keys_are_captured_and_text_reaches_the_field() {
    i_slint_backend_testing::init_no_event_loop();
    let app = AppWindow::new().unwrap();
    let seen = Rc::new(RefCell::new(Vec::<String>::new()));
    let log = Rc::clone(&seen);
    app.on_key(move |text, _, _, _| {
        log.borrow_mut().push(text.to_string());
        // Like the app in a text field: arrows up/down are navigation, letters are typed.
        text == slint::SharedString::from(Key::DownArrow)
    });
    app.global::<FormBridge>().set_focused(FormField::Source);
    app.global::<AppState>().set_screen(Screen::Form);
    app.show().unwrap();
    slint::platform::update_timers_and_animations();
    // The URL field takes the focus when the form opens.
    app.window().request_redraw();
    slint::platform::update_timers_and_animations();

    press(&app, "a");
    press(&app, Key::DownArrow);
    press(&app, "b");
    // The shortcut letters and space are typed like any other (specification 003).
    press(&app, "f");
    press(&app, " ");
    app.window()
        .dispatch_event(WindowEvent::KeyPressRepeated { text: "m".into() });
    slint::platform::update_timers_and_animations();

    let seen = seen.borrow();
    assert_eq!(seen.len(), 6, "{seen:?}");
    assert_eq!(app.global::<FormBridge>().get_url(), "abf m");
}
