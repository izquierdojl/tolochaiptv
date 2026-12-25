//! The "Sharing" page (specification 005, block B; contracts/input-actions.md). It only
//! decides; the application talks to the network.

use crate::input::{Action, Direction};

pub const CODE_DIGITS: usize = 8;
/// The keypad, three columns: 1-9, then erase, 0 and "join".
pub const KEYPAD_COLUMNS: usize = 3;
pub const KEYPAD_ERASE: usize = 9;
pub const KEYPAD_ZERO: usize = 10;
pub const KEYPAD_JOIN: usize = 11;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceRow {
    /// What the application knows it by.
    pub id: [u8; 16],
    pub name: String,
    pub connected: bool,
    /// Already written for the user; empty if never.
    pub last_contact: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharingProblem {
    Incompatible,
    Removed,
    Network,
    WrongCode,
    CodeExpired,
    Failed,
}

/// What the application knows about the group.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Group {
    pub in_group: bool,
    pub devices: Vec<DeviceRow>,
    pub pending: bool,
    pub problem: Option<SharingProblem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    Show,
    Enter,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SharingPage {
    /// Not sharing.
    Off,
    /// What is going to be shared, before the first time (FR-026).
    Consent(Then),
    ShowCode,
    /// Looking for the device that shows a code.
    Search,
    EnterCode,
    Joining,
    Group,
    Rename,
    ConfirmRemove(usize),
    ConfirmLeave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharingFocus {
    Show,
    Enter,
    Back,
    Accept,
    Cancel,
    /// A device showing a code.
    Found(usize),
    /// A key of the keypad.
    Key(usize),
    /// The button that takes a device out.
    Remove(usize),
    Add,
    SyncNow,
    Rename,
    Leave,
    Name,
    Save,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SharingEffect {
    None,
    Changed,
    Close,
    ShowCode,
    CancelCode,
    Search,
    StopSearch,
    /// Join the found device with this number, with this code.
    Join {
        found: usize,
        code: String,
    },
    Remove([u8; 16]),
    Leave,
    SyncNow,
    Rename(String),
}

#[derive(Debug, Clone)]
pub struct SharingView {
    page: SharingPage,
    focused: SharingFocus,
    group: Group,
    name: String,
    new_name: String,
    code: String,
    typed: String,
    found: Vec<String>,
    chosen: usize,
    /// The search has gone on for a while without finding anyone.
    nobody: bool,
}

impl SharingView {
    pub fn new(name: &str, group: Group) -> Self {
        let page = if group.in_group {
            SharingPage::Group
        } else {
            SharingPage::Off
        };
        let mut view = Self {
            page,
            focused: SharingFocus::Back,
            group,
            name: name.to_owned(),
            new_name: String::new(),
            code: String::new(),
            typed: String::new(),
            found: Vec::new(),
            chosen: 0,
            nobody: false,
        };
        view.focused = view.rows()[0];
        view
    }

    pub fn page(&self) -> &SharingPage {
        &self.page
    }
    pub fn focused(&self) -> SharingFocus {
        self.focused
    }
    pub fn group(&self) -> &Group {
        &self.group
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn new_name(&self) -> &str {
        &self.new_name
    }
    /// The code this device shows.
    pub fn code(&self) -> &str {
        &self.code
    }
    /// The digits written so far.
    pub fn typed(&self) -> &str {
        &self.typed
    }
    pub fn found(&self) -> &[String] {
        &self.found
    }
    /// A text field has the focus.
    pub fn text_focused(&self) -> bool {
        self.page == SharingPage::Rename && self.focused == SharingFocus::Name
    }

    /// A click or a tap on the name field.
    pub fn focus_name(&mut self) -> SharingEffect {
        if self.page != SharingPage::Rename {
            return SharingEffect::None;
        }
        self.move_to(SharingFocus::Name)
    }

    pub fn set_new_name(&mut self, name: &str) {
        self.new_name = name.to_owned();
    }

    /// The focus targets of the page, top to bottom.
    pub fn rows(&self) -> Vec<SharingFocus> {
        use SharingFocus as F;
        match &self.page {
            SharingPage::Off => vec![F::Show, F::Enter, F::Back],
            SharingPage::Consent(_) => vec![F::Cancel, F::Accept],
            SharingPage::ShowCode | SharingPage::Joining => vec![F::Cancel],
            SharingPage::Search => (0..self.found.len())
                .map(F::Found)
                .chain([F::Cancel])
                .collect(),
            SharingPage::EnterCode => (0..12).map(F::Key).chain([F::Cancel]).collect(),
            SharingPage::Group => (0..self.group.devices.len())
                .map(F::Remove)
                .chain([F::Add, F::SyncNow, F::Rename, F::Leave, F::Back])
                .collect(),
            SharingPage::Rename => vec![F::Name, F::Save, F::Cancel],
            SharingPage::ConfirmRemove(_) | SharingPage::ConfirmLeave => {
                vec![F::Cancel, F::Accept]
            }
        }
    }

    fn go(&mut self, page: SharingPage) -> SharingEffect {
        self.page = page;
        self.nobody = false;
        self.focused = match self.page {
            SharingPage::EnterCode => SharingFocus::Key(0),
            SharingPage::Group => SharingFocus::Add,
            _ => self.rows()[0],
        };
        SharingEffect::Changed
    }

    fn home(&mut self) -> SharingEffect {
        if self.group.in_group {
            self.go(SharingPage::Group)
        } else {
            self.go(SharingPage::Off)
        }
    }

    /// What the application knows now; the page only changes if the group came or went.
    pub fn set_group(&mut self, group: Group) {
        let was = self.group.in_group;
        let removing = match self.page {
            SharingPage::ConfirmRemove(i) => self.group.devices.get(i).map(|d| d.id),
            _ => None,
        };
        self.group = group;
        match self.page {
            // The code stays on screen until it is used or closed.
            SharingPage::ShowCode | SharingPage::Consent(_) => {}
            _ if was != self.group.in_group => {
                self.home();
            }
            SharingPage::ConfirmRemove(_) => {
                match self
                    .group
                    .devices
                    .iter()
                    .position(|d| Some(d.id) == removing)
                {
                    Some(i) => self.page = SharingPage::ConfirmRemove(i),
                    None => {
                        self.home();
                    }
                }
            }
            _ => {}
        }
        if !self.rows().contains(&self.focused) {
            self.focused = self.rows()[0];
        }
    }

    pub fn start(&mut self, then: Then) -> SharingEffect {
        if !self.group.in_group {
            return self.go(SharingPage::Consent(then));
        }
        self.begin(then)
    }

    fn begin(&mut self, then: Then) -> SharingEffect {
        match then {
            Then::Show => {
                self.code.clear();
                self.go(SharingPage::ShowCode);
                SharingEffect::ShowCode
            }
            Then::Enter => {
                self.found.clear();
                self.typed.clear();
                self.go(SharingPage::Search);
                SharingEffect::Search
            }
        }
    }

    pub fn accept(&mut self) -> SharingEffect {
        match self.page.clone() {
            SharingPage::Consent(then) => self.begin(then),
            SharingPage::ConfirmRemove(i) => {
                let id = self.group.devices.get(i).map(|d| d.id);
                self.go(SharingPage::Group);
                id.map_or(SharingEffect::Changed, SharingEffect::Remove)
            }
            SharingPage::ConfirmLeave => {
                self.group = Group::default();
                self.go(SharingPage::Off);
                SharingEffect::Leave
            }
            SharingPage::Rename => {
                let name = self.new_name.trim().to_owned();
                self.go(SharingPage::Group);
                if name.is_empty() || name == self.name {
                    return SharingEffect::Changed;
                }
                self.name.clone_from(&name);
                SharingEffect::Rename(name)
            }
            _ => SharingEffect::None,
        }
    }

    pub fn cancel(&mut self) -> SharingEffect {
        match self.page {
            SharingPage::Off | SharingPage::Group => SharingEffect::Close,
            SharingPage::ShowCode => {
                self.home();
                SharingEffect::CancelCode
            }
            SharingPage::Search => {
                self.home();
                SharingEffect::StopSearch
            }
            SharingPage::EnterCode => {
                self.go(SharingPage::Search);
                SharingEffect::Changed
            }
            SharingPage::Joining => SharingEffect::None,
            SharingPage::Consent(_)
            | SharingPage::Rename
            | SharingPage::ConfirmRemove(_)
            | SharingPage::ConfirmLeave => self.home(),
        }
    }

    pub fn code_ready(&mut self, code: &str) {
        code.clone_into(&mut self.code);
    }

    /// The code shown was used, or ran out.
    pub fn code_over(&mut self, used: bool) {
        if self.page != SharingPage::ShowCode {
            return;
        }
        if !used {
            self.group.problem = Some(SharingProblem::CodeExpired);
        }
        self.group.in_group |= used;
        self.home();
    }

    pub fn set_found(&mut self, names: Vec<String>) {
        self.found = names;
        if self.page == SharingPage::Search && !self.rows().contains(&self.focused) {
            self.focused = self.rows()[0];
        }
    }

    /// The search has taken long: with nobody found, say what to check (FR-062).
    pub fn search_takes_long(&mut self) {
        self.nobody = self.page == SharingPage::Search;
    }

    /// Nobody was found: the firewall of either device may be why.
    pub fn nobody_found(&self) -> bool {
        self.nobody && self.page == SharingPage::Search && self.found.is_empty()
    }

    pub fn choose(&mut self, found: usize) -> SharingEffect {
        if self.page != SharingPage::Search || found >= self.found.len() {
            return SharingEffect::None;
        }
        self.chosen = found;
        self.typed.clear();
        self.group.problem = None;
        self.go(SharingPage::EnterCode)
    }

    pub fn digit(&mut self, digit: u8) -> SharingEffect {
        if self.page != SharingPage::EnterCode || digit > 9 || self.typed.len() == CODE_DIGITS {
            return SharingEffect::None;
        }
        self.typed.push(char::from(b'0' + digit));
        // Complete: "join" is one press away.
        if self.typed.len() == CODE_DIGITS {
            self.focused = SharingFocus::Key(KEYPAD_JOIN);
        }
        SharingEffect::Changed
    }

    /// A key of the keypad, pressed with the pointer or with "OK".
    pub fn press(&mut self, key: usize) -> SharingEffect {
        if self.page != SharingPage::EnterCode {
            return SharingEffect::None;
        }
        self.focused = SharingFocus::Key(key);
        match key {
            KEYPAD_ERASE => {
                self.typed.pop();
                SharingEffect::Changed
            }
            KEYPAD_ZERO => self.digit(0),
            KEYPAD_JOIN => self.join(),
            _ => self.digit(u8::try_from(key + 1).unwrap_or(10)),
        }
    }

    fn join(&mut self) -> SharingEffect {
        if self.typed.len() < CODE_DIGITS {
            return SharingEffect::Changed;
        }
        let effect = SharingEffect::Join {
            found: self.chosen,
            code: self.typed.clone(),
        };
        self.go(SharingPage::Joining);
        effect
    }

    pub fn joined(&mut self) {
        self.group.in_group = true;
        self.group.problem = None;
        self.go(SharingPage::Group);
    }

    pub fn join_failed(&mut self, problem: SharingProblem) {
        self.typed.clear();
        self.go(SharingPage::EnterCode);
        self.group.problem = Some(problem);
    }

    pub fn ask_remove(&mut self, device: usize) -> SharingEffect {
        if device >= self.group.devices.len() {
            return SharingEffect::None;
        }
        self.go(SharingPage::ConfirmRemove(device))
    }

    pub fn ask_leave(&mut self) -> SharingEffect {
        self.go(SharingPage::ConfirmLeave)
    }

    pub fn ask_rename(&mut self) -> SharingEffect {
        self.new_name.clone_from(&self.name);
        self.go(SharingPage::Rename)
    }

    fn step(&mut self, down: bool) -> SharingEffect {
        let rows = self.rows();
        let at = rows.iter().position(|&r| r == self.focused).unwrap_or(0);
        let next = if down {
            (at + 1).min(rows.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        self.move_to(rows[next])
    }

    fn move_to(&mut self, focus: SharingFocus) -> SharingEffect {
        if focus == self.focused {
            return SharingEffect::None;
        }
        self.focused = focus;
        SharingEffect::Changed
    }

    /// Arrows on the keypad move as on a grid; "Cancel" is below it.
    fn keypad(&mut self, direction: Direction) -> SharingEffect {
        let target = match (self.focused, direction) {
            (SharingFocus::Key(k), Direction::Left | Direction::Previous) => {
                SharingFocus::Key(k.saturating_sub(1))
            }
            (SharingFocus::Key(k), Direction::Right | Direction::Next) => {
                SharingFocus::Key((k + 1).min(KEYPAD_JOIN))
            }
            (SharingFocus::Key(k), Direction::Up) if k >= KEYPAD_COLUMNS => {
                SharingFocus::Key(k - KEYPAD_COLUMNS)
            }
            (SharingFocus::Key(k), Direction::Down) if k + KEYPAD_COLUMNS <= KEYPAD_JOIN => {
                SharingFocus::Key(k + KEYPAD_COLUMNS)
            }
            (SharingFocus::Key(_), Direction::Down) => SharingFocus::Cancel,
            (SharingFocus::Cancel, Direction::Up) => SharingFocus::Key(KEYPAD_ZERO),
            (focus, _) => focus,
        };
        self.move_to(target)
    }

    fn activate(&mut self) -> SharingEffect {
        use SharingFocus as F;
        match self.focused {
            F::Show | F::Add => self.start(Then::Show),
            F::Enter => self.start(Then::Enter),
            F::Back | F::Cancel => self.cancel(),
            F::Accept | F::Save => self.accept(),
            F::Found(i) => self.choose(i),
            F::Key(k) => self.press(k),
            F::Remove(i) => self.ask_remove(i),
            F::SyncNow => SharingEffect::SyncNow,
            F::Rename => self.ask_rename(),
            F::Leave => self.ask_leave(),
            F::Name => self.step(true),
        }
    }

    pub fn apply(&mut self, action: Action) -> SharingEffect {
        match action {
            Action::MoveFocus(direction) if self.page == SharingPage::EnterCode => {
                self.keypad(direction)
            }
            Action::MoveFocus(Direction::Up | Direction::Previous | Direction::Left) => {
                self.step(false)
            }
            Action::MoveFocus(Direction::Down | Direction::Next | Direction::Right) => {
                self.step(true)
            }
            Action::DigitInput(digit) => self.digit(digit),
            Action::Activate => self.activate(),
            Action::Back => self.cancel(),
            _ => SharingEffect::None,
        }
    }
}
