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
    /// Announce new versions (specification 005).
    UpdateCheck,
    /// The guide of the active playlist (specification 005).
    Guide,
    /// The devices that share their data (specification 005).
    Sharing,
    /// Export and import (specification 005).
    Backup,
    About,
    Group(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsEffect {
    None,
    Changed,
    /// Apply now (`select_bundled_translation`) and save.
    Language(Language),
    Startup(StartupChannel),
    UpdateCheck(bool),
    /// Turn the guide of the active playlist on or off.
    Guide(bool),
    OpenAbout,
    OpenBackup,
    OpenSharing,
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
    update_check: bool,
    /// `None` without a playlist: there is no row.
    guide: Option<bool>,
    focused: SettingsItem,
}

impl SettingsView {
    pub fn new(language: Language, startup: StartupChannel, groups: Vec<GroupToggle>) -> Self {
        Self {
            language,
            startup,
            groups,
            update_check: false,
            guide: None,
            focused: SettingsItem::Language,
        }
    }

    /// As saved.
    #[must_use]
    pub fn with_update_check(mut self, update_check: bool) -> Self {
        self.update_check = update_check;
        self
    }
    pub fn update_check(&self) -> bool {
        self.update_check
    }

    pub fn set_update_check(&mut self, on: bool) -> SettingsEffect {
        self.focused = SettingsItem::UpdateCheck;
        if on == self.update_check {
            return SettingsEffect::Changed;
        }
        self.update_check = on;
        SettingsEffect::UpdateCheck(on)
    }

    #[must_use]
    pub fn with_guide(mut self, guide: Option<bool>) -> Self {
        self.guide = guide;
        self
    }
    pub fn guide(&self) -> Option<bool> {
        self.guide
    }

    pub fn set_guide(&mut self, on: bool) -> SettingsEffect {
        let Some(current) = self.guide else {
            return SettingsEffect::None;
        };
        self.focused = SettingsItem::Guide;
        if on == current {
            return SettingsEffect::Changed;
        }
        self.guide = Some(on);
        SettingsEffect::Guide(on)
    }

    pub fn open_sharing(&mut self) -> SettingsEffect {
        self.focused = SettingsItem::Sharing;
        SettingsEffect::OpenSharing
    }

    /// Back from "Sharing": its row keeps the focus.
    pub fn focus_sharing(&mut self) -> SettingsEffect {
        self.focused = SettingsItem::Sharing;
        SettingsEffect::Changed
    }

    pub fn open_backup(&mut self) -> SettingsEffect {
        self.focused = SettingsItem::Backup;
        SettingsEffect::OpenBackup
    }

    /// Back from "Backup": its row keeps the focus.
    pub fn focus_backup(&mut self) -> SettingsEffect {
        self.focused = SettingsItem::Backup;
        SettingsEffect::Changed
    }

    /// Back from "About": its row keeps the focus.
    pub fn focus_about(&mut self) -> SettingsEffect {
        self.focused = SettingsItem::About;
        SettingsEffect::Changed
    }

    pub fn open_about(&mut self) -> SettingsEffect {
        self.focused = SettingsItem::About;
        SettingsEffect::OpenAbout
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
        self.focused
    }

    /// The rows from top to bottom.
    fn rows(&self) -> impl Iterator<Item = SettingsItem> + '_ {
        [
            SettingsItem::Language,
            SettingsItem::Startup,
            SettingsItem::UpdateCheck,
        ]
        .into_iter()
        .chain(self.guide.map(|_| SettingsItem::Guide))
        .chain([
            SettingsItem::Sharing,
            SettingsItem::Backup,
            SettingsItem::About,
        ])
        .chain((0..self.groups.len()).map(SettingsItem::Group))
    }

    /// Moves the focus one row, staying at the ends.
    fn step(&mut self, down: bool) -> SettingsEffect {
        let next = if down {
            self.rows().skip_while(|r| *r != self.focused).nth(1)
        } else {
            self.rows().take_while(|r| *r != self.focused).last()
        };
        match next {
            Some(row) => {
                self.focused = row;
                SettingsEffect::Changed
            }
            None => SettingsEffect::None,
        }
    }

    pub fn set_language(&mut self, language: Language) -> SettingsEffect {
        self.focused = SettingsItem::Language;
        if language == self.language {
            return SettingsEffect::Changed;
        }
        self.language = language;
        SettingsEffect::Language(language)
    }

    pub fn set_startup(&mut self, startup: StartupChannel) -> SettingsEffect {
        self.focused = SettingsItem::Startup;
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
        self.focused = SettingsItem::Group(index);
        group.hidden = !group.hidden;
        SettingsEffect::GroupHidden {
            norm: group.norm.clone(),
            hidden: group.hidden,
        }
    }

    pub fn apply(&mut self, action: Action) -> SettingsEffect {
        match action {
            Action::MoveFocus(Direction::Up | Direction::Previous) => self.step(false),
            Action::MoveFocus(Direction::Down | Direction::Next) => self.step(true),
            Action::MoveFocus(Direction::Left | Direction::Right) | Action::Activate => {
                self.change()
            }
            Action::Back | Action::Settings => SettingsEffect::Close,
            _ => SettingsEffect::None,
        }
    }

    fn change(&mut self) -> SettingsEffect {
        match self.focused {
            SettingsItem::Language => self.set_language(match self.language {
                Language::Es => Language::En,
                Language::En => Language::Es,
            }),
            SettingsItem::Startup => self.set_startup(match self.startup {
                StartupChannel::None => StartupChannel::LastWatched,
                StartupChannel::LastWatched => StartupChannel::None,
            }),
            SettingsItem::UpdateCheck => self.set_update_check(!self.update_check),
            SettingsItem::Guide => self.set_guide(self.guide != Some(true)),
            SettingsItem::About => self.open_about(),
            SettingsItem::Backup => self.open_backup(),
            SettingsItem::Sharing => self.open_sharing(),
            SettingsItem::Group(i) => self.toggle_group(i),
        }
    }
}
