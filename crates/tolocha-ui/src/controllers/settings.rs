//! Settings (FR-036…FR-038): language, startup channel and the groups of the active playlist
//! that are shown or hidden.

use tolocha_core::model::{Language, StartupChannel};

use crate::input::{Action, Direction};

/// A group of the active playlist and whether it is hidden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupToggle {
    /// data-model.md HiddenGroup.group_norm ("" for "Sin grupo").
    pub norm: String,
    /// As shown in the list ("" for "Sin grupo").
    pub name: String,
    pub hidden: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsItem {
    Language,
    Startup,
    Group(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsEffect {
    None,
    Changed,
    /// Apply now (`select_bundled_translation`) and save.
    Language(Language),
    Startup(StartupChannel),
    GroupHidden {
        norm: String,
        hidden: bool,
    },
    Close,
}

#[derive(Debug, Clone)]
pub struct SettingsView {
    language: Language,
    startup: StartupChannel,
    groups: Vec<GroupToggle>,
    focused: usize,
}

impl SettingsView {
    pub fn new(language: Language, startup: StartupChannel, groups: Vec<GroupToggle>) -> Self {
        Self {
            language,
            startup,
            groups,
            focused: 0,
        }
    }

    pub fn language(&self) -> Language {
        self.language
    }
    pub fn startup(&self) -> StartupChannel {
        self.startup
    }
    pub fn groups(&self) -> &[GroupToggle] {
        &self.groups
    }
    pub fn focused(&self) -> SettingsItem {
        item(self.focused)
    }

    fn len(&self) -> usize {
        2 + self.groups.len()
    }

    pub fn set_language(&mut self, language: Language) -> SettingsEffect {
        self.focused = 0;
        if language == self.language {
            return SettingsEffect::Changed;
        }
        self.language = language;
        SettingsEffect::Language(language)
    }

    pub fn set_startup(&mut self, startup: StartupChannel) -> SettingsEffect {
        self.focused = 1;
        if startup == self.startup {
            return SettingsEffect::Changed;
        }
        self.startup = startup;
        SettingsEffect::Startup(startup)
    }

    /// Pointer: show or hide a group.
    pub fn toggle_group(&mut self, index: usize) -> SettingsEffect {
        let Some(group) = self.groups.get_mut(index) else {
            return SettingsEffect::None;
        };
        self.focused = 2 + index;
        group.hidden = !group.hidden;
        SettingsEffect::GroupHidden {
            norm: group.norm.clone(),
            hidden: group.hidden,
        }
    }

    pub fn apply(&mut self, action: Action) -> SettingsEffect {
        match action {
            Action::MoveFocus(Direction::Up | Direction::Previous) if self.focused > 0 => {
                self.focused -= 1;
                SettingsEffect::Changed
            }
            Action::MoveFocus(Direction::Down | Direction::Next)
                if self.focused + 1 < self.len() =>
            {
                self.focused += 1;
                SettingsEffect::Changed
            }
            Action::MoveFocus(Direction::Left | Direction::Right) | Action::Activate => {
                self.change()
            }
            Action::Back | Action::Settings => SettingsEffect::Close,
            _ => SettingsEffect::None,
        }
    }

    fn change(&mut self) -> SettingsEffect {
        match item(self.focused) {
            SettingsItem::Language => self.set_language(match self.language {
                Language::Es => Language::En,
                Language::En => Language::Es,
            }),
            SettingsItem::Startup => self.set_startup(match self.startup {
                StartupChannel::None => StartupChannel::LastWatched,
                StartupChannel::LastWatched => StartupChannel::None,
            }),
            SettingsItem::Group(i) => self.toggle_group(i),
        }
    }
}

fn item(index: usize) -> SettingsItem {
    match index {
        0 => SettingsItem::Language,
        1 => SettingsItem::Startup,
        n => SettingsItem::Group(n - 2),
    }
}
