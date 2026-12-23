//! Add-playlist form (FR-001, FR-004, FR-005, FR-045), also used to edit a playlist (FR-006).
//!
//! The form never loses what the user typed: cancelling the file picker, a failed load or a
//! cancelled load all go back to editing with every field intact.

use tolocha_core::library::{
    AddError, GuideChoice, ManageError, NewPlaylist, PlaylistEdit, propose_name,
};
use tolocha_core::model::{
    CertificateProblem, GuideMode, LoadError, PlaylistId, PlaylistName, PlaylistNameError,
    PlaylistSource, RefreshPolicy,
};
use tolocha_core::ports::{StoredPlaylist, StoredSource};
use tolocha_core::redact::SecretUrl;

use crate::file_picker::{FilePicker, PickedFile};
use crate::input::{Action, Direction};

/// Focus targets, top to bottom; `Cancel` sits left of `Save` on the last row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Kind,
    Source,
    Name,
    UserAgent,
    Referrer,
    /// The three choices of the guide, and its address when it is another one.
    Guide,
    GuideUrl,
    Cancel,
    Save,
}

/// What the app must do after an action on the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormEffect {
    None,
    /// Focus or contents changed: refresh the view.
    Changed,
    /// Open the file picker (on a worker thread).
    PickFile,
    /// Start loading the playlist returned by [`PlaylistForm::submit`].
    Submit,
    /// Leave the form without saving.
    Close,
    /// Cancel the load in progress.
    CancelLoad,
}

/// Where the playlist comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Url,
    File,
}

/// Where the guide comes from (FR-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideKind {
    /// The one the playlist declares.
    Declared,
    Custom,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormState {
    Editing,
    /// Loading the source; `bytes` read so far.
    Loading {
        bytes: u64,
    },
}

/// Inline error shown under the form (FR-004). The text lives in the UI translations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormError {
    MissingUrl,
    InvalidUrl,
    MissingFile,
    MissingGuideUrl,
    InvalidGuideUrl,
    NameTooLong,
    DuplicateName,
    Unreachable,
    Timeout,
    HttpStatus(u16),
    NotM3u,
    /// The URL is a stream (HLS master playlist), not a channel list.
    LooksLikeStream,
    Empty,
    Unreadable,
    Storage,
    /// The server's certificate was refused. There is no way to go on anyway (FR-010).
    Certificate(CertificateProblem),
}

impl FormError {
    fn from_load(error: &LoadError) -> Option<Self> {
        Some(match error {
            LoadError::Unreachable => Self::Unreachable,
            LoadError::Timeout => Self::Timeout,
            LoadError::HttpStatus(code) => Self::HttpStatus(*code),
            LoadError::Certificate(problem) => Self::Certificate(*problem),
            LoadError::NotM3u {
                looks_like_stream: true,
            } => Self::LooksLikeStream,
            LoadError::NotM3u { .. } => Self::NotM3u,
            LoadError::Empty => Self::Empty,
            LoadError::Io => Self::Unreadable,
            LoadError::Cancelled => return None,
        })
    }

    fn from_add(error: &AddError) -> Option<Self> {
        match error {
            AddError::InvalidName(PlaylistNameError::TooLong) => Some(Self::NameTooLong),
            // An empty name is never sent: the form proposes one.
            AddError::InvalidName(PlaylistNameError::Empty) => Some(Self::Storage),
            AddError::DuplicateName => Some(Self::DuplicateName),
            AddError::Load(load) => Self::from_load(load),
            AddError::Store(_) | AddError::Secret(_) => Some(Self::Storage),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlaylistForm {
    kind: SourceKind,
    url: String,
    picked: Option<PickedFile>,
    name: String,
    user_agent: String,
    referrer: String,
    guide: GuideKind,
    guide_url: String,
    state: FormState,
    error: Option<FormError>,
    /// `PlaylistName::uniqueness_key` of the existing playlists.
    taken: Vec<String>,
    focused: Field,
    editing: Option<Original>,
}

/// The playlist being edited, as it was when the form opened.
#[derive(Debug, Clone)]
struct Original {
    id: PlaylistId,
    name: String,
    kind: SourceKind,
    /// The text the URL field started with (the redacted URL: credentials are never shown).
    url: String,
    file: Option<PickedFile>,
    refresh: RefreshPolicy,
    guide: GuideKind,
    /// The text the guide address field started with, redacted.
    guide_url: String,
}

impl PlaylistForm {
    /// An empty form; `taken` are the names of the existing playlists.
    pub fn new(taken: impl IntoIterator<Item = String>) -> Self {
        Self {
            kind: SourceKind::Url,
            url: String::new(),
            picked: None,
            name: String::new(),
            user_agent: String::new(),
            referrer: String::new(),
            guide: GuideKind::Declared,
            guide_url: String::new(),
            state: FormState::Editing,
            error: None,
            taken: taken.into_iter().map(|n| n.to_lowercase()).collect(),
            focused: Field::Source,
            editing: None,
        }
    }

    /// A form filled with an existing playlist. `taken` are the names of the other playlists.
    /// The URL field shows the redacted URL; the source changes only if the user edits it.
    pub fn edit(row: &StoredPlaylist, taken: impl IntoIterator<Item = String>) -> Self {
        let mut form = Self::new(taken);
        let (kind, url, file) = match &row.source {
            StoredSource::Url { redacted, .. } => (SourceKind::Url, redacted.to_string(), None),
            StoredSource::File { path } => (
                SourceKind::File,
                String::new(),
                Some(PickedFile::Path(path.clone())),
            ),
            StoredSource::ImportedFile {
                original_name,
                stored,
            } => (
                SourceKind::File,
                String::new(),
                Some(PickedFile::Imported {
                    original_name: original_name.clone(),
                    stored: stored.clone(),
                }),
            ),
        };
        form.kind = kind;
        form.url.clone_from(&url);
        form.picked.clone_from(&file);
        form.name = row.name.as_str().to_owned();
        form.user_agent = row.user_agent.clone().unwrap_or_default();
        form.referrer = row.referrer.clone().unwrap_or_default();
        form.focused = Field::Name;
        form.guide = match row.guide.mode {
            GuideMode::Auto => GuideKind::Declared,
            GuideMode::Custom => GuideKind::Custom,
            // Not asked yet counts as none: nothing changes unless a choice is made.
            GuideMode::Ask | GuideMode::Off => GuideKind::Off,
        };
        form.guide_url = row
            .guide
            .custom
            .as_ref()
            .map(|c| c.redacted.to_string())
            .unwrap_or_default();
        form.editing = Some(Original {
            guide: form.guide,
            guide_url: form.guide_url.clone(),
            id: row.id,
            name: form.name.clone(),
            kind,
            url,
            file,
            refresh: row.refresh,
        });
        form
    }

    /// The playlist being edited, if this is the edit form.
    pub fn editing(&self) -> Option<PlaylistId> {
        self.editing.as_ref().map(|o| o.id)
    }

    /// Validates the edit form. The source is `None` when it was not changed.
    pub fn submit_edit(&mut self) -> Result<PlaylistEdit, FormError> {
        let result = self.validate_edit();
        self.error = result.as_ref().err().copied();
        result
    }

    fn validate_edit(&self) -> Result<PlaylistEdit, FormError> {
        let original = self.editing.as_ref().ok_or(FormError::Storage)?;
        let unchanged = self.kind == original.kind
            && match self.kind {
                SourceKind::Url => self.url.trim() == original.url,
                SourceKind::File => self.picked == original.file,
            };
        let source = if unchanged {
            None
        } else {
            Some(self.source()?)
        };
        let name = match self.name.trim() {
            "" => original.name.clone(),
            name => name.to_owned(),
        };
        let parsed = PlaylistName::new(&name).map_err(|_| FormError::NameTooLong)?;
        if self.taken.contains(&parsed.uniqueness_key()) {
            return Err(FormError::DuplicateName);
        }
        let same_guide = self.guide == original.guide
            && (self.guide != GuideKind::Custom || self.guide_url.trim() == original.guide_url);
        let guide = if same_guide {
            None
        } else if self.guide == GuideKind::Custom && self.guide_url.trim() == original.guide_url {
            // Back to the address given before, which the field only shows redacted.
            Some(GuideChoice::KeepCustom)
        } else {
            Some(self.guide_choice()?)
        };
        Ok(PlaylistEdit {
            guide,
            name,
            source,
            user_agent: non_empty(&self.user_agent),
            referrer: non_empty(&self.referrer),
            refresh: original.refresh,
        })
    }

    /// Saving the edit failed.
    pub fn edit_failed(&mut self, error: &ManageError) {
        self.error = Some(match error {
            ManageError::DuplicateName => FormError::DuplicateName,
            ManageError::InvalidName(_) => FormError::NameTooLong,
            ManageError::NotFound | ManageError::Store(_) | ManageError::Secret(_) => {
                FormError::Storage
            }
        });
    }

    pub fn guide(&self) -> GuideKind {
        self.guide
    }
    pub fn guide_url(&self) -> &str {
        &self.guide_url
    }

    pub fn set_guide(&mut self, guide: GuideKind) {
        if !self.is_loading() {
            self.guide = guide;
            self.error = None;
        }
    }

    pub fn set_guide_url(&mut self, url: &str) {
        if !self.is_loading() {
            url.clone_into(&mut self.guide_url);
            self.error = None;
        }
    }

    fn guide_choice(&self) -> Result<GuideChoice, FormError> {
        Ok(match self.guide {
            GuideKind::Declared => GuideChoice::Declared,
            GuideKind::Off => GuideChoice::Off,
            GuideKind::Custom => {
                let url = self.guide_url.trim();
                if url.is_empty() {
                    return Err(FormError::MissingGuideUrl);
                }
                if !is_http_url(url) {
                    return Err(FormError::InvalidGuideUrl);
                }
                GuideChoice::Custom(SecretUrl::new(url))
            }
        })
    }

    pub fn kind(&self) -> SourceKind {
        self.kind
    }
    pub fn url(&self) -> &str {
        &self.url
    }
    pub fn picked(&self) -> Option<&PickedFile> {
        self.picked.as_ref()
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }
    pub fn referrer(&self) -> &str {
        &self.referrer
    }
    pub fn state(&self) -> FormState {
        self.state
    }
    pub fn error(&self) -> Option<FormError> {
        self.error
    }
    pub fn is_loading(&self) -> bool {
        matches!(self.state, FormState::Loading { .. })
    }

    pub fn focused(&self) -> Field {
        self.focused
    }

    /// The focus moved by pointer or touch.
    pub fn focus(&mut self, field: Field) {
        self.focused = field;
    }

    /// Whether the focused element is a text field (keys go to it first).
    pub fn text_focused(&self) -> bool {
        !self.is_loading()
            && match self.focused {
                Field::Source => self.kind == SourceKind::Url,
                Field::Name | Field::UserAgent | Field::Referrer | Field::GuideUrl => true,
                Field::Kind | Field::Guide | Field::Cancel | Field::Save => false,
            }
    }

    pub fn apply(&mut self, action: Action) -> FormEffect {
        if self.is_loading() {
            return match action {
                Action::Back | Action::Activate => FormEffect::CancelLoad,
                _ => FormEffect::None,
            };
        }
        match action {
            Action::MoveFocus(dir) => self.move_focus(dir),
            Action::Activate => match self.focused {
                Field::Kind => {
                    self.toggle_kind();
                    FormEffect::Changed
                }
                Field::Source if self.kind == SourceKind::File => FormEffect::PickFile,
                Field::Source | Field::Name | Field::UserAgent => self.move_focus(Direction::Down),
                Field::Guide => {
                    self.set_guide(match self.guide {
                        GuideKind::Declared => GuideKind::Custom,
                        GuideKind::Custom => GuideKind::Off,
                        GuideKind::Off => GuideKind::Declared,
                    });
                    FormEffect::Changed
                }
                Field::Referrer | Field::GuideUrl | Field::Save => FormEffect::Submit,
                Field::Cancel => FormEffect::Close,
            },
            Action::Back => FormEffect::Close,
            _ => FormEffect::None,
        }
    }

    fn toggle_kind(&mut self) {
        self.set_kind(match self.kind {
            SourceKind::Url => SourceKind::File,
            SourceKind::File => SourceKind::Url,
        });
    }

    fn move_focus(&mut self, dir: Direction) -> FormEffect {
        use Field as F;
        let next = match (self.focused, dir) {
            (F::Kind, Direction::Left | Direction::Right) => {
                self.toggle_kind();
                return FormEffect::Changed;
            }
            (F::Kind, Direction::Down | Direction::Next) => F::Source,
            (F::Source, Direction::Up | Direction::Previous) => F::Kind,
            (F::Source, Direction::Down | Direction::Next) => F::Name,
            (F::Name, Direction::Up | Direction::Previous) => F::Source,
            (F::Name, Direction::Down | Direction::Next) => F::UserAgent,
            (F::UserAgent, Direction::Up | Direction::Previous) => F::Name,
            (F::UserAgent, Direction::Down | Direction::Next) => F::Referrer,
            (F::Referrer, Direction::Up | Direction::Previous) => F::UserAgent,
            (F::Referrer, Direction::Down | Direction::Next) => F::Guide,
            (F::Guide, Direction::Left) => {
                self.set_guide(match self.guide {
                    GuideKind::Declared | GuideKind::Custom => GuideKind::Declared,
                    GuideKind::Off => GuideKind::Custom,
                });
                return FormEffect::Changed;
            }
            (F::Guide, Direction::Right) => {
                self.set_guide(match self.guide {
                    GuideKind::Declared => GuideKind::Custom,
                    GuideKind::Custom | GuideKind::Off => GuideKind::Off,
                });
                return FormEffect::Changed;
            }
            (F::Guide, Direction::Up | Direction::Previous) => F::Referrer,
            (F::Guide, Direction::Down | Direction::Next) => {
                if self.guide == GuideKind::Custom {
                    F::GuideUrl
                } else {
                    F::Save
                }
            }
            (F::GuideUrl, Direction::Up | Direction::Previous) => F::Guide,
            (F::GuideUrl, Direction::Down | Direction::Next) => F::Save,
            (F::Save, Direction::Left | Direction::Previous) => F::Cancel,
            (F::Cancel, Direction::Right | Direction::Next) => F::Save,
            (F::Save | F::Cancel, Direction::Up) => {
                if self.guide == GuideKind::Custom {
                    F::GuideUrl
                } else {
                    F::Guide
                }
            }
            _ => return FormEffect::None,
        };
        self.focused = next;
        FormEffect::Changed
    }

    pub fn set_kind(&mut self, kind: SourceKind) {
        if !self.is_loading() {
            self.kind = kind;
            self.error = None;
        }
    }

    pub fn set_url(&mut self, url: impl Into<String>) {
        if !self.is_loading() {
            self.url = url.into();
            if matches!(
                self.error,
                Some(FormError::MissingUrl | FormError::InvalidUrl)
            ) {
                self.error = None;
            }
        }
    }

    pub fn set_name(&mut self, name: impl Into<String>) {
        if !self.is_loading() {
            self.name = name.into();
            if matches!(
                self.error,
                Some(FormError::NameTooLong | FormError::DuplicateName)
            ) {
                self.error = None;
            }
        }
    }

    pub fn set_user_agent(&mut self, value: impl Into<String>) {
        if !self.is_loading() {
            self.user_agent = value.into();
        }
    }

    pub fn set_referrer(&mut self, value: impl Into<String>) {
        if !self.is_loading() {
            self.referrer = value.into();
        }
    }

    /// Opens the picker. Returns whether a file was picked; cancelling keeps the form as it was.
    pub fn pick_file(&mut self, picker: &dyn FilePicker) -> bool {
        if self.is_loading() {
            return false;
        }
        match picker.pick_playlist() {
            Some(file) => {
                self.set_picked(file);
                true
            }
            None => false,
        }
    }

    /// Stores a file picked asynchronously (the picker ran on a worker thread).
    pub fn set_picked(&mut self, file: PickedFile) {
        if !self.is_loading() {
            self.picked = Some(file);
            self.kind = SourceKind::File;
            self.error = None;
        }
    }

    /// The source as currently entered.
    pub fn source(&self) -> Result<PlaylistSource, FormError> {
        match self.kind {
            SourceKind::Url => {
                let url = self.url.trim();
                if url.is_empty() {
                    return Err(FormError::MissingUrl);
                }
                if !is_http_url(url) {
                    return Err(FormError::InvalidUrl);
                }
                Ok(PlaylistSource::from_url(SecretUrl::new(url)))
            }
            SourceKind::File => self
                .picked
                .clone()
                .map(PickedFile::into_source)
                .ok_or(FormError::MissingFile),
        }
    }

    /// Name used when the name field is empty (FR-001).
    pub fn proposed_name(&self) -> Option<String> {
        let source = self.source().ok()?;
        Some(propose_name(&source, &self.taken).as_str().to_owned())
    }

    /// What the form shows for the source: the redacted URL or the file name (FR-045).
    pub fn source_display(&self) -> String {
        match self.kind {
            SourceKind::Url => self
                .source()
                .map(|s| s.to_string())
                .unwrap_or_else(|_| self.url.trim().to_owned()),
            SourceKind::File => self
                .picked
                .as_ref()
                .map(PickedFile::display_name)
                .unwrap_or_default(),
        }
    }

    /// Validates the form and, if valid, starts loading.
    pub fn submit(&mut self) -> Result<NewPlaylist, FormError> {
        let result = self.validate();
        match &result {
            Ok(_) => {
                self.error = None;
                self.state = FormState::Loading { bytes: 0 };
            }
            Err(error) => self.error = Some(*error),
        }
        result
    }

    fn validate(&self) -> Result<NewPlaylist, FormError> {
        if self.is_loading() {
            return Err(FormError::Storage);
        }
        let source = self.source()?;
        let mut new = NewPlaylist::new(source);
        let name = self.name.trim();
        if !name.is_empty() {
            let parsed = PlaylistName::new(name).map_err(|_| FormError::NameTooLong)?;
            if self.taken.contains(&parsed.uniqueness_key()) {
                return Err(FormError::DuplicateName);
            }
            new = new.named(name);
        }
        new.user_agent = non_empty(&self.user_agent);
        new.referrer = non_empty(&self.referrer);
        new.guide = self.guide_choice()?;
        Ok(new)
    }

    pub fn progress(&mut self, bytes: u64) {
        if self.is_loading() {
            self.state = FormState::Loading { bytes };
        }
    }

    /// The load failed or was cancelled: back to editing with the input intact.
    pub fn failed(&mut self, error: &AddError) {
        self.state = FormState::Editing;
        self.error = FormError::from_add(error);
    }

    /// The user cancelled the load.
    pub fn cancelled(&mut self) {
        self.state = FormState::Editing;
        self.error = None;
    }
}

fn non_empty(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn is_http_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"));
    match rest {
        Some(rest) => {
            let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
            let host = authority.rsplit('@').next().unwrap_or_default();
            !host.is_empty() && !host.starts_with(':') && !url.contains(char::is_whitespace)
        }
        None => false,
    }
}
