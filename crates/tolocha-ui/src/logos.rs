//! Logos of the visible rows (FR-012, FR-013). The models ask for the rows the lists build,
//! which are only the visible ones; the application fetches them elsewhere and delivers a file.
//!
//! Everything here lives on the UI thread. Decoded images are bounded, so scrolling a long
//! list does not keep every logo in memory (SC-007).

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::rc::Rc;

/// Decoded logos kept; comfortably more than fits on a screen.
const KEPT: usize = 128;

#[derive(Debug, Clone)]
enum State {
    Pending,
    Ready(slint::Image),
    Failed,
}

type Requester = Rc<dyn Fn(&str)>;

#[derive(Default)]
struct Logos {
    requester: Option<Requester>,
    states: HashMap<String, State>,
    /// Finished entries, oldest first.
    order: VecDeque<String>,
}

thread_local! {
    static LOGOS: RefCell<Logos> = RefCell::default();
}

/// Sets who fetches a logo. It is called while a list is being built, so it must only queue.
pub fn set_requester(requester: impl Fn(&str) + 'static) {
    LOGOS.with_borrow_mut(|logos| logos.requester = Some(Rc::new(requester)));
}

/// The logo of `url` if it is ready; otherwise asks for it once.
pub fn lookup(url: &str) -> Option<slint::Image> {
    let requester = LOGOS.with_borrow_mut(|logos| match logos.states.get(url) {
        Some(State::Ready(image)) => Err(Some(image.clone())),
        Some(State::Pending | State::Failed) => Err(None),
        None => {
            let requester = logos.requester.clone().ok_or(None)?;
            logos.states.insert(url.to_owned(), State::Pending);
            Ok(requester)
        }
    });
    match requester {
        Ok(request) => {
            request(url);
            None
        }
        Err(image) => image,
    }
}

/// The result of a request. Returns whether there is a picture to show.
pub fn deliver(url: &str, file: Option<&Path>) -> bool {
    let image = file.and_then(|path| slint::Image::load_from_path(path).ok());
    let ready = image.is_some();
    LOGOS.with_borrow_mut(|logos| {
        let state = image.map_or(State::Failed, State::Ready);
        logos.states.insert(url.to_owned(), state);
        logos.order.push_back(url.to_owned());
        while logos.order.len() > KEPT {
            if let Some(old) = logos.order.pop_front() {
                logos.states.remove(&old);
            }
        }
    });
    ready
}

/// Forgets a request that was dropped before being served, so it can be asked again.
pub fn abandon(url: &str) {
    LOGOS.with_borrow_mut(|logos| {
        if matches!(logos.states.get(url), Some(State::Pending)) {
            logos.states.remove(url);
        }
    });
}
