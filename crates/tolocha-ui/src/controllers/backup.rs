//! The "Backup" page: export and import the configuration (specification 005, block D).
//! It only decides; files and passwords are used by the application.

use crate::input::{Action, Direction};

/// The shortest password accepted (contracts/backup-format.md).
pub const MIN_PASSWORD: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupPage {
    Home,
    /// The password of a new copy.
    Export,
    /// The password of the chosen file.
    Password,
    /// What the file has, and how to import it.
    Summary,
    /// "Replace" asks once more.
    Confirm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupFocus {
    Export,
    Import,
    Password,
    Again,
    Show,
    /// "Save" of an export and "Open" of an import.
    Accept,
    Combine,
    Replace,
    Cancel,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupError {
    WeakPassword,
    Mismatch,
    NotABackup,
    NewerFormat,
    /// Or a damaged file: they cannot be told apart.
    WrongPassword,
    TooLarge,
    NoPicker,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub device_name: String,
    pub date: String,
    pub lists: Vec<String>,
    pub without_content: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Lists too large to go with their content.
    Saved {
        without_content: Vec<String>,
    },
    Imported,
}

#[derive(Clone, PartialEq, Eq)]
pub enum BackupEffect {
    None,
    Changed,
    Close,
    /// Ask where to save, then write.
    Save {
        password: String,
    },
    ChooseFile,
    Open {
        password: String,
    },
    Import {
        replace: bool,
    },
    /// The file chosen is not going to be used.
    Discard,
}

impl std::fmt::Debug for BackupEffect {
    /// Without the password.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::None => "None",
            Self::Changed => "Changed",
            Self::Close => "Close",
            Self::Save { .. } => "Save",
            Self::ChooseFile => "ChooseFile",
            Self::Open { .. } => "Open",
            Self::Import { replace: true } => "Import(replace)",
            Self::Import { replace: false } => "Import(combine)",
            Self::Discard => "Discard",
        })
    }
}

#[derive(Clone)]
pub struct BackupView {
    page: BackupPage,
    focused: BackupFocus,
    /// This device shares with others: "Replace" is not offered.
    grouped: bool,
    password: String,
    again: String,
    show: bool,
    working: bool,
    error: Option<BackupError>,
    summary: Option<Summary>,
    outcome: Option<Outcome>,
}

impl std::fmt::Debug for BackupView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BackupView")
            .field("page", &self.page)
            .field("focused", &self.focused)
            .finish_non_exhaustive()
    }
}

impl BackupView {
    pub fn new(grouped: bool) -> Self {
        Self {
            page: BackupPage::Home,
            focused: BackupFocus::Export,
            grouped,
            password: String::new(),
            again: String::new(),
            show: false,
            working: false,
            error: None,
            summary: None,
            outcome: None,
        }
    }

    pub fn page(&self) -> &BackupPage {
        &self.page
    }
    pub fn focused(&self) -> BackupFocus {
        self.focused
    }
    pub fn grouped(&self) -> bool {
        self.grouped
    }
    pub fn password(&self) -> &str {
        &self.password
    }
    pub fn again(&self) -> &str {
        &self.again
    }
    pub fn shows_password(&self) -> bool {
        self.show
    }
    pub fn working(&self) -> bool {
        self.working
    }
    pub fn error(&self) -> Option<BackupError> {
        self.error
    }
    pub fn summary(&self) -> Option<&Summary> {
        self.summary.as_ref()
    }
    pub fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }
    /// A text field has the focus: keys type in it.
    pub fn text_focused(&self) -> bool {
        matches!(self.focused, BackupFocus::Password | BackupFocus::Again)
    }

    pub fn set_password(&mut self, text: &str) {
        self.password = text.to_owned();
    }
    pub fn set_again(&mut self, text: &str) {
        self.again = text.to_owned();
    }

    pub fn toggle_show(&mut self) -> BackupEffect {
        self.show = !self.show;
        self.focused = BackupFocus::Show;
        BackupEffect::Changed
    }

    /// A click or a tap on a field.
    pub fn focus(&mut self, focus: BackupFocus) -> BackupEffect {
        if self.working || !self.rows().contains(&focus) || self.focused == focus {
            return BackupEffect::None;
        }
        self.focused = focus;
        BackupEffect::Changed
    }

    fn go(&mut self, page: BackupPage) -> BackupEffect {
        use BackupFocus as F;
        self.page = page;
        self.error = None;
        self.focused = match page {
            BackupPage::Home => F::Export,
            BackupPage::Export | BackupPage::Password => F::Password,
            BackupPage::Summary => F::Combine,
            BackupPage::Confirm => F::Cancel,
        };
        if matches!(page, BackupPage::Home | BackupPage::Summary) {
            self.password.clear();
            self.again.clear();
            self.show = false;
        }
        if page == BackupPage::Home {
            self.summary = None;
        }
        BackupEffect::Changed
    }

    pub fn start_export(&mut self) -> BackupEffect {
        self.outcome = None;
        self.go(BackupPage::Export)
    }

    pub fn start_import(&mut self) -> BackupEffect {
        self.outcome = None;
        self.error = None;
        self.focused = BackupFocus::Import;
        BackupEffect::ChooseFile
    }

    /// A file that looks like a backup was chosen.
    pub fn chosen(&mut self) {
        self.go(BackupPage::Password);
    }

    pub fn save(&mut self) -> BackupEffect {
        if self.working || self.page != BackupPage::Export {
            return BackupEffect::None;
        }
        if self.password.chars().count() < MIN_PASSWORD {
            self.error = Some(BackupError::WeakPassword);
            return BackupEffect::Changed;
        }
        if self.password != self.again {
            self.error = Some(BackupError::Mismatch);
            return BackupEffect::Changed;
        }
        self.working = true;
        self.error = None;
        BackupEffect::Save {
            password: self.password.clone(),
        }
    }

    pub fn open(&mut self) -> BackupEffect {
        if self.working || self.page != BackupPage::Password || self.password.is_empty() {
            return BackupEffect::None;
        }
        self.working = true;
        self.error = None;
        BackupEffect::Open {
            password: self.password.clone(),
        }
    }

    /// The file opened: what it holds.
    pub fn opened(&mut self, summary: Summary) {
        self.working = false;
        self.go(BackupPage::Summary);
        self.summary = Some(summary);
    }

    pub fn combine(&mut self) -> BackupEffect {
        if self.working || self.page != BackupPage::Summary {
            return BackupEffect::None;
        }
        self.working = true;
        BackupEffect::Import { replace: false }
    }

    pub fn replace(&mut self) -> BackupEffect {
        if self.working || self.grouped {
            return BackupEffect::None;
        }
        match self.page {
            BackupPage::Summary => self.go(BackupPage::Confirm),
            BackupPage::Confirm => {
                self.working = true;
                BackupEffect::Import { replace: true }
            }
            _ => BackupEffect::None,
        }
    }

    pub fn finished(&mut self, outcome: Outcome) {
        self.working = false;
        self.go(BackupPage::Home);
        self.outcome = Some(outcome);
    }

    /// The export was left without choosing a destination.
    pub fn abandoned(&mut self) {
        self.working = false;
    }

    pub fn failed(&mut self, error: BackupError) {
        self.working = false;
        // A wrong password is typed again; anything else starts over.
        let stay = error == BackupError::WrongPassword && self.page == BackupPage::Password;
        if !stay {
            self.go(BackupPage::Home);
        }
        self.error = Some(error);
    }

    pub fn cancel(&mut self) -> BackupEffect {
        if self.working {
            return BackupEffect::None;
        }
        match self.page {
            BackupPage::Home => BackupEffect::Close,
            BackupPage::Confirm => self.go(BackupPage::Summary),
            BackupPage::Export => self.go(BackupPage::Home),
            BackupPage::Password | BackupPage::Summary => {
                self.go(BackupPage::Home);
                BackupEffect::Discard
            }
        }
    }

    /// The focus targets of the page, top to bottom.
    pub fn rows(&self) -> Vec<BackupFocus> {
        use BackupFocus as F;
        match self.page {
            BackupPage::Home => vec![F::Export, F::Import, F::Back],
            BackupPage::Export => vec![F::Password, F::Again, F::Show, F::Accept, F::Cancel],
            BackupPage::Password => vec![F::Password, F::Show, F::Accept, F::Cancel],
            BackupPage::Summary if self.grouped => vec![F::Combine, F::Cancel],
            BackupPage::Summary => vec![F::Combine, F::Replace, F::Cancel],
            BackupPage::Confirm => vec![F::Cancel, F::Replace],
        }
    }

    fn step(&mut self, down: bool) -> BackupEffect {
        let rows = self.rows();
        let at = rows.iter().position(|&r| r == self.focused).unwrap_or(0);
        let next = if down {
            (at + 1).min(rows.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        if next == at {
            return BackupEffect::None;
        }
        self.focused = rows[next];
        BackupEffect::Changed
    }

    fn activate(&mut self) -> BackupEffect {
        use BackupFocus as F;
        match self.focused {
            F::Export => self.start_export(),
            F::Import => self.start_import(),
            F::Back | F::Cancel => self.cancel(),
            F::Password | F::Again => self.step(true),
            F::Show => self.toggle_show(),
            F::Accept if self.page == BackupPage::Export => self.save(),
            F::Accept => self.open(),
            F::Combine => self.combine(),
            F::Replace => self.replace(),
        }
    }

    pub fn apply(&mut self, action: Action) -> BackupEffect {
        if self.working {
            return BackupEffect::None;
        }
        match action {
            Action::MoveFocus(Direction::Up | Direction::Previous | Direction::Left) => {
                self.step(false)
            }
            Action::MoveFocus(Direction::Down | Direction::Next | Direction::Right) => {
                self.step(true)
            }
            Action::Activate => self.activate(),
            Action::Back => self.cancel(),
            _ => BackupEffect::None,
        }
    }
}
