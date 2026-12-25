//! Everything the guide says of one programme, over the grid, the programmes of a channel or the
//! video (specification 005, FR-012, FR-015 and FR-064).

use tolocha_core::guide::Programme;

use crate::input::{Action, Direction};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardButton {
    /// Watch the channel: the programme is on now.
    Watch,
    /// The data of the stream being played.
    Technical,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardEffect {
    None,
    Changed,
    /// A button was pressed; the card is over with any of them.
    Pressed(CardButton),
}

#[derive(Debug, Clone)]
pub struct Card {
    programme: Programme,
    buttons: Vec<CardButton>,
    focused: usize,
    scroll: i32,
}

impl Card {
    /// `first`: what can be done besides closing it. It gets the focus.
    pub fn new(programme: Programme, first: Option<CardButton>) -> Self {
        Self {
            programme,
            buttons: first.into_iter().chain([CardButton::Close]).collect(),
            focused: 0,
            scroll: 0,
        }
    }

    pub fn programme(&self) -> &Programme {
        &self.programme
    }
    pub fn buttons(&self) -> &[CardButton] {
        &self.buttons
    }
    pub fn focused(&self) -> usize {
        self.focused
    }
    /// Steps asked for, down less up. Only the view knows where the text ends.
    pub fn scroll(&self) -> i32 {
        self.scroll
    }

    /// A button was clicked.
    pub fn choose(&mut self, index: usize) -> CardEffect {
        self.buttons
            .get(index)
            .map_or(CardEffect::None, |&b| CardEffect::Pressed(b))
    }

    pub fn apply(&mut self, action: Action) -> CardEffect {
        use Direction as D;
        match action {
            Action::MoveFocus(D::Left | D::Previous) => self.focus(self.focused.saturating_sub(1)),
            Action::MoveFocus(D::Right | D::Next) => self.focus(self.focused + 1),
            Action::MoveFocus(D::Up) | Action::ChannelPrev => self.scroll_by(-1),
            Action::MoveFocus(D::Down) | Action::ChannelNext => self.scroll_by(1),
            Action::Activate => self.choose(self.focused),
            // The keys that open it close it too.
            Action::Back | Action::ContextMenu | Action::ToggleInfo | Action::Guide => {
                CardEffect::Pressed(CardButton::Close)
            }
            _ => CardEffect::None,
        }
    }

    fn focus(&mut self, index: usize) -> CardEffect {
        let index = index.min(self.buttons.len() - 1);
        if index == self.focused {
            return CardEffect::None;
        }
        self.focused = index;
        CardEffect::Changed
    }

    fn scroll_by(&mut self, steps: i32) -> CardEffect {
        self.scroll = self.scroll.wrapping_add(steps);
        CardEffect::Changed
    }
}
