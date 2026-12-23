//! The playlist form on a phone held sideways: whatever has the focus is on screen, also above
//! the on-screen keyboard.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use i_slint_backend_testing::ElementHandle;
use slint::ComponentHandle;
use tolocha_ui::{AppState, AppWindow, FormBridge, FormField, Screen};

/// Width, height and what the keyboard takes, of an average phone and of a small one.
const PHONES: [(u32, u32, f32); 2] = [(914, 411, 260.0), (640, 360, 248.0)];

fn settle() {
    // `changed` handlers run on the next turn, and Slint animates the scroll to a text field.
    for _ in 0..20 {
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(100));
        slint::platform::update_timers_and_animations();
    }
}

#[test]
fn the_focused_field_or_button_is_visible() {
    i_slint_backend_testing::init_no_event_loop();
    let app = AppWindow::new().unwrap();
    // The labels below are the source strings, whatever the language of the system.
    slint::select_bundled_translation("en").unwrap();
    app.global::<AppState>().set_screen(Screen::Form);
    app.show().unwrap();

    let form = app.global::<FormBridge>();
    let fields = [
        (FormField::Source, "Playlist address"),
        (FormField::Name, "Name (optional)"),
        (FormField::UserAgent, "User-Agent (optional)"),
        (FormField::Referrer, "Referer (optional)"),
        (FormField::Save, "Save"),
        (FormField::Cancel, "Cancel"),
        (FormField::Kind, "Address (URL)"),
    ];
    for (width, height, taken) in PHONES {
        app.window()
            .set_size(slint::PhysicalSize::new(width, height));
        form.set_keyboard_height(0.0);
        form.set_focused(FormField::Kind);
        settle();

        for keyboard in [0.0, taken] {
            form.set_keyboard_height(keyboard);
            for (field, label) in fields {
                form.set_focused(field);
                settle();
                // The last one with the label: the box of a field, not the text above it. What is
                // scrolled out of sight is not found.
                let element = ElementHandle::find_by_accessible_label(&app, label)
                    .last()
                    .unwrap_or_else(|| panic!("no element {label}"));
                let top = element.absolute_position().y;
                let bottom = top + element.size().height;
                let limit = height as f32 - keyboard;
                // Less than this is rounding.
                assert!(
                    top >= -0.01 && bottom <= limit + 0.01,
                    "{label} with keyboard {keyboard}: {top}..{bottom}, visible 0..{limit}"
                );
            }
        }

        // The keyboard opens after a button has the focus. (For a text field Slint does the scrolling,
        // with the keyboard of the system, which a test cannot open.)
        form.set_keyboard_height(0.0);
        form.set_focused(FormField::Save);
        settle();
        form.set_keyboard_height(taken);
        settle();
        let element = ElementHandle::find_by_accessible_label(&app, "Save")
            .next()
            .unwrap();
        let bottom = element.absolute_position().y + element.size().height;
        assert!(bottom <= height as f32 - taken + 0.01);
    }
}
