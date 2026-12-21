//! "OK" held on a D-pad opens the context menu (contracts/input-actions.md), so a short press
//! only activates when the key is released.

use std::time::Duration;

use crate::input::Action;

/// Holding "OK" this long asks for the context menu.
pub const HOLD: Duration = Duration::from_millis(600);

#[derive(Debug, Default)]
pub struct LongPress {
    pending: bool,
}

impl LongPress {
    /// The key went down: start the hold timer.
    pub fn press(&mut self) {
        self.pending = true;
    }

    /// The key went up before the timer fired.
    pub fn release(&mut self) -> Option<Action> {
        std::mem::take(&mut self.pending).then_some(Action::Activate)
    }

    /// The hold timer fired.
    pub fn timeout(&mut self) -> Option<Action> {
        std::mem::take(&mut self.pending).then_some(Action::ContextMenu)
    }

    /// Something else happened first.
    pub fn cancel(&mut self) {
        self.pending = false;
    }
}
