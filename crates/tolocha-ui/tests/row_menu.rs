//! The menu of a row can be found with the pointer (specification 005, FR-057).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::Cell;
use std::rc::Rc;

use i_slint_backend_testing::ElementHandle;
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, ModelRc, VecModel};
use tolocha_ui::{AppState, AppWindow, BrowseBridge, BrowseColumn, ChannelItem, Screen};

#[test]
fn the_button_of_a_marked_row_opens_its_menu_and_does_not_play_it() {
    i_slint_backend_testing::init_no_event_loop();
    let app = AppWindow::new().unwrap();
    // The label is the source string, whatever the language of the system.
    slint::select_bundled_translation("en").unwrap();
    app.window()
        .set_size(slint::LogicalSize::new(1280.0, 720.0));
    app.show().unwrap();
    let bridge = app.global::<BrowseBridge>();
    let row = |name: &str, watched| ChannelItem {
        name: name.into(),
        watched,
        ..ChannelItem::default()
    };
    bridge.set_channels(ModelRc::new(VecModel::from(vec![
        row("Uno", false),
        row("Dos", true),
    ])));
    bridge.set_column(BrowseColumn::Channels);
    app.global::<AppState>().set_screen(Screen::Browse);
    let menu = Rc::new(Cell::new(-1));
    let played = Rc::new(Cell::new(-1));
    bridge.on_channel_menu({
        let menu = Rc::clone(&menu);
        move |i| menu.set(i)
    });
    bridge.on_channel_clicked({
        let played = Rc::clone(&played);
        move |i| played.set(i)
    });

    let starred = Rc::new(Cell::new(-1));
    bridge.on_star_clicked({
        let starred = Rc::clone(&starred);
        move |i| starred.set(i)
    });
    let click = |label: &str, nth: usize| {
        let element = ElementHandle::find_by_accessible_label(&app, label)
            .nth(nth)
            .expect("the button is there");
        let (at, size) = (element.absolute_position(), element.size());
        let position = LogicalPosition::new(at.x + size.width / 2.0, at.y + size.height / 2.0);
        let button = PointerEventButton::Left;
        let window = app.window();
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed { position, button });
        window.dispatch_event(WindowEvent::PointerReleased { position, button });
        (menu.take(), starred.take(), played.take())
    };
    // 0 stands for nothing here: only the second row is clicked.
    for cell in [&menu, &starred, &played] {
        cell.set(0);
    }
    assert_eq!(click("Options of Dos", 0), (1, 0, 0));
    assert_eq!(click("Add to favorites", 1), (0, 1, 0));
}
