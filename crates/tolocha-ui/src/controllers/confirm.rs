//! Two-button confirmation ("Borrar historial", FR-032). Focus starts on "Cancelar" so a stray
//! OK never destroys data.

use crate::input::{Action, Direction};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmEffect {
    None,
    Changed,
    Confirmed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Confirm {
    confirm_focused: bool,
}

impl Confirm {
    pub fn confirm_focused(&self) -> bool {
        self.confirm_focused
    }

    pub fn apply(&mut self, action: Action) -> ConfirmEffect {
        match action {
            Action::MoveFocus(Direction::Left | Direction::Previous) if self.confirm_focused => {
                self.confirm_focused = false;
                ConfirmEffect::Changed
            }
            Action::MoveFocus(Direction::Right | Direction::Next) if !self.confirm_focused => {
                self.confirm_focused = true;
                ConfirmEffect::Changed
            }
            Action::Activate if self.confirm_focused => ConfirmEffect::Confirmed,
            Action::Activate | Action::Back => ConfirmEffect::Cancelled,
            _ => ConfirmEffect::None,
        }
    }
}
