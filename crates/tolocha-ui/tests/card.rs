//! Specification 005, FR-012 and FR-064: the data of a programme, with what can be done from there.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::Cell;
use std::rc::Rc;

use i_slint_backend_testing::ElementHandle;
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};
use tolocha_core::guide::Programme;
use tolocha_ui::controllers::card::{Card, CardButton, CardEffect};
use tolocha_ui::input::{Action, Direction};
use tolocha_ui::{AppWindow, CardBridge, present};

fn programme(description: &str) -> Programme {
    Programme {
        start: 1000,
        stop: Some(4600),
        title: "Telediario".into(),
        description: Some(description.into()),
        ..Programme::default()
    }
}

#[test]
fn the_button_that_does_something_has_the_focus() {
    let mut card = Card::new(programme("Noticias"), Some(CardButton::Watch));
    assert_eq!(card.buttons(), [CardButton::Watch, CardButton::Close]);
    assert_eq!(
        card.apply(Action::Activate),
        CardEffect::Pressed(CardButton::Watch)
    );
    let mv = Action::MoveFocus;
    assert_eq!(card.apply(mv(Direction::Right)), CardEffect::Changed);
    assert_eq!(card.apply(mv(Direction::Right)), CardEffect::None);
    assert_eq!(
        card.apply(Action::Activate),
        CardEffect::Pressed(CardButton::Close)
    );
    assert_eq!(card.apply(mv(Direction::Left)), CardEffect::Changed);
    assert_eq!(card.focused(), 0);
    card.apply(mv(Direction::Down));
    card.apply(mv(Direction::Down));
    card.apply(mv(Direction::Up));
    assert_eq!(card.scroll(), 1);
    for action in [Action::Back, Action::ToggleInfo, Action::ContextMenu] {
        assert_eq!(card.apply(action), CardEffect::Pressed(CardButton::Close));
    }
    let card = Card::new(programme(""), None);
    assert_eq!(card.buttons(), [CardButton::Close]);
}

#[test]
fn a_long_description_leaves_the_buttons_in_reach() {
    i_slint_backend_testing::init_no_event_loop();
    let app = AppWindow::new().unwrap();
    slint::select_bundled_translation("en").unwrap();
    // A small phone held sideways.
    let (width, height) = (640.0, 360.0);
    app.window()
        .set_size(slint::LogicalSize::new(width, height));
    app.show().unwrap();
    let text = "Una descripción muy larga del programa. ".repeat(60);
    let mut card = Card::new(programme(&text), Some(CardButton::Technical));
    present::card(&app, Some(&card), "en");
    let pressed = Rc::new(Cell::new(-1));
    app.global::<CardBridge>().on_clicked({
        let pressed = Rc::clone(&pressed);
        move |i| pressed.set(i)
    });
    for (index, label) in ["Technical info", "Close"].into_iter().enumerate() {
        let button = ElementHandle::find_by_accessible_label(&app, label)
            .next()
            .expect("the button is there");
        let (at, size) = (button.absolute_position(), button.size());
        assert!(at.y >= 0.0 && at.y + size.height <= height, "{label}");
        let position = LogicalPosition::new(at.x + size.width / 2.0, at.y + size.height / 2.0);
        let button = PointerEventButton::Left;
        for event in [
            WindowEvent::PointerMoved { position },
            WindowEvent::PointerPressed { position, button },
            WindowEvent::PointerReleased { position, button },
        ] {
            app.window().dispatch_event(event);
        }
        assert_eq!(pressed.get(), i32::try_from(index).unwrap());
    }

    // The arrows move the text, and stop at its ends.
    let top = |app: &AppWindow| {
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(100));
        slint::platform::update_timers_and_animations();
        ElementHandle::find_by_accessible_label(app, text.as_str())
            .next()
            .map(|e| e.absolute_position().y)
    };
    let start = top(&app).expect("the description is there");
    let mut press = |direction| {
        card.apply(Action::MoveFocus(direction));
        present::card(&app, Some(&card), "en");
        top(&app).expect("the description is there")
    };
    assert!(press(Direction::Down) < start);
    for _ in 0..100 {
        press(Direction::Down);
    }
    let end = press(Direction::Down);
    assert!(press(Direction::Up) > end, "it did not go past the end");
    for _ in 0..100 {
        press(Direction::Up);
    }
    assert!((press(Direction::Up) - start).abs() < 0.01);
    present::card(&app, None, "en");
    assert!(!app.global::<CardBridge>().get_open());
}
