//! The "About" page: the running version, the check for a newer one and, where the platform
//! can, its download and installation (specification 005, block C; data-model.md states).

use std::path::PathBuf;
use std::sync::Arc;

use tolocha_core::model::Timestamp;
use tolocha_core::ports::{InstallOutcome, InstallSupport, Links, UpdateInstaller};
use tolocha_core::release::{Apk, CheckError, CheckResult, DownloadError, Release, Version};

use crate::input::{Action, Direction};

pub const PROJECT_PAGE: &str = tolocha_core::release::PROJECT_URL;

/// Parts of others that the app is made of, with their licences.
pub const COMPONENTS: &[(&str, &str)] = &[
    ("mpv / libmpv", "GPL-2.0-or-later"),
    ("FFmpeg", "GPL-2.0-or-later"),
    ("libass", "ISC"),
    ("Slint", "GPL-3.0"),
    ("SQLite", "Public domain"),
    ("rusqlite", "MIT"),
    ("ureq, rustls", "MIT / Apache-2.0"),
    ("keyring-core", "MIT / Apache-2.0"),
    ("BLAKE3", "CC0 / Apache-2.0"),
    ("serde, postcard", "MIT / Apache-2.0"),
    ("encoding_rs", "MIT / Apache-2.0"),
    ("quick-xml", "MIT"),
    ("chrono", "MIT / Apache-2.0"),
    ("flate2", "MIT / Apache-2.0"),
    ("webbrowser", "MIT / Apache-2.0"),
    ("snow", "Apache-2.0 / MIT"),
    ("spake2", "MIT / Apache-2.0"),
    ("argon2, chacha20poly1305", "MIT / Apache-2.0"),
    ("unicode-normalization", "MIT / Apache-2.0"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallProblem {
    NoSpace,
    Download,
    Invalid,
    OtherSignature,
    Rejected,
}

/// How far the installation of a new version went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Install {
    Ready,
    NeedsPermission,
    Downloading {
        done: u64,
    },
    Verifying,
    /// The installer of the system has it.
    Opened,
    Problem(InstallProblem),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AboutState {
    Idle,
    Checking,
    UpToDate,
    Failed(CheckError),
    Newer { release: Release, install: Install },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AboutButton {
    Check,
    /// "Update" or "View the release".
    Update,
    Cancel,
    Project,
    Licenses,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AboutEffect {
    None,
    Changed,
    Check,
    Download(Apk),
    Cancel,
    OpenPermission,
    OpenLink(String),
    Close,
}

pub struct About {
    installer: Arc<dyn UpdateInstaller>,
    /// Where the package is downloaded to.
    package: PathBuf,
    state: AboutState,
    checked_at: Option<Timestamp>,
    focused: AboutButton,
    licenses: bool,
    scroll: u32,
    link_failed: Option<String>,
}

impl std::fmt::Debug for About {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("About")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

impl About {
    pub fn new(
        installer: Arc<dyn UpdateInstaller>,
        package: PathBuf,
        checked_at: Option<Timestamp>,
    ) -> Self {
        Self {
            installer,
            package,
            state: AboutState::Idle,
            checked_at,
            focused: AboutButton::Check,
            licenses: false,
            scroll: 0,
            link_failed: None,
        }
    }

    pub fn state(&self) -> &AboutState {
        &self.state
    }
    pub fn checked_at(&self) -> Option<Timestamp> {
        self.checked_at
    }
    pub fn focused(&self) -> AboutButton {
        self.focused
    }
    pub fn licenses_open(&self) -> bool {
        self.licenses
    }
    /// Steps scrolled down in the notes (or in the list of components).
    pub fn scroll(&self) -> u32 {
        self.scroll
    }
    /// An address nothing could open, to be shown so that it can be copied.
    pub fn address_to_show(&self) -> Option<&str> {
        self.link_failed.as_deref()
    }

    /// Whether the new version can be installed from here.
    pub fn installs(&self) -> bool {
        self.installer.support() == InstallSupport::Install
            && matches!(&self.state, AboutState::Newer { release, .. } if release.apk.is_some())
    }

    fn busy(&self) -> Option<Install> {
        match &self.state {
            AboutState::Newer { install, .. }
                if matches!(install, Install::Downloading { .. } | Install::Verifying) =>
            {
                Some(*install)
            }
            _ => None,
        }
    }

    /// The buttons from left to right.
    pub fn buttons(&self) -> Vec<AboutButton> {
        let mut buttons = Vec::with_capacity(4);
        match self.busy() {
            Some(Install::Downloading { .. }) => buttons.push(AboutButton::Cancel),
            Some(_) => {}
            None => {
                buttons.push(AboutButton::Check);
                if matches!(self.state, AboutState::Newer { .. }) {
                    buttons.push(AboutButton::Update);
                }
            }
        }
        buttons.extend([AboutButton::Project, AboutButton::Licenses]);
        buttons
    }

    fn keep_focus(&mut self) {
        let buttons = self.buttons();
        if !buttons.contains(&self.focused) {
            self.focused = buttons[0];
        }
    }

    fn set_install(&mut self, to: Install) {
        if let AboutState::Newer { install, .. } = &mut self.state {
            *install = to;
        }
        self.keep_focus();
    }

    /// The result of the check asked for.
    pub fn checked(&mut self, result: CheckResult, at: Timestamp) {
        if self.busy().is_some() {
            return;
        }
        self.checked_at = Some(at);
        self.scroll = 0;
        self.state = match result {
            CheckResult::Newer(release) => AboutState::Newer {
                release,
                install: Install::Ready,
            },
            CheckResult::UpToDate => AboutState::UpToDate,
            CheckResult::Failed(err) => AboutState::Failed(err),
        };
        self.keep_focus();
    }

    /// Bytes downloaded so far.
    pub fn progress(&mut self, done: u64) {
        if matches!(self.busy(), Some(Install::Downloading { .. })) {
            self.set_install(Install::Downloading { done });
        }
    }

    /// The download ended.
    pub fn downloaded(&mut self, result: Result<(), DownloadError>) {
        self.set_install(match result {
            Ok(()) => Install::Verifying,
            Err(DownloadError::Cancelled) => Install::Ready,
            Err(DownloadError::Disk) => Install::Problem(InstallProblem::NoSpace),
            Err(DownloadError::Network | DownloadError::Incomplete) => {
                Install::Problem(InstallProblem::Download)
            }
        });
    }

    pub fn installed(&mut self, outcome: InstallOutcome) {
        self.set_install(match outcome {
            InstallOutcome::Opened => Install::Opened,
            InstallOutcome::Invalid => Install::Problem(InstallProblem::Invalid),
            InstallOutcome::OtherSignature => Install::Problem(InstallProblem::OtherSignature),
            InstallOutcome::Rejected => Install::Problem(InstallProblem::Rejected),
        });
    }

    pub fn open_link(&mut self, links: &dyn Links, url: &str) {
        self.link_failed = (!links.open(url)).then(|| url.to_owned());
    }

    /// Pointer, or "OK" on the focused button.
    pub fn activate(&mut self, button: AboutButton) -> AboutEffect {
        if !self.buttons().contains(&button) {
            return AboutEffect::None;
        }
        self.focused = button;
        match button {
            AboutButton::Check if self.state == AboutState::Checking => AboutEffect::None,
            AboutButton::Check => {
                self.state = AboutState::Checking;
                self.scroll = 0;
                AboutEffect::Check
            }
            AboutButton::Update => self.update(),
            AboutButton::Cancel => AboutEffect::Cancel,
            AboutButton::Project => AboutEffect::OpenLink(PROJECT_PAGE.to_owned()),
            AboutButton::Licenses => {
                self.licenses = !self.licenses;
                self.scroll = 0;
                AboutEffect::Changed
            }
        }
    }

    fn update(&mut self) -> AboutEffect {
        let AboutState::Newer { release, install } = &self.state else {
            return AboutEffect::None;
        };
        let (page, apk, install) = (release.page_url.clone(), release.apk.clone(), *install);
        let Some(apk) = apk.filter(|_| self.installer.support() == InstallSupport::Install) else {
            return AboutEffect::OpenLink(page);
        };
        if install == Install::NeedsPermission && !self.installer.can_install() {
            // Pressing it again goes to the setting; back from there it starts over.
            self.set_install(Install::Ready);
            return AboutEffect::OpenPermission;
        }
        if !self.installer.can_install() {
            self.set_install(Install::NeedsPermission);
            return AboutEffect::Changed;
        }
        // The package exists twice while the system copies it (research.md R-54).
        let needed = apk.size.saturating_mul(2);
        if self
            .installer
            .free_space(&self.package)
            .is_some_and(|free| free < needed)
        {
            self.set_install(Install::Problem(InstallProblem::NoSpace));
            return AboutEffect::Changed;
        }
        self.set_install(Install::Downloading { done: 0 });
        AboutEffect::Download(apk)
    }

    pub fn apply(&mut self, action: Action) -> AboutEffect {
        match action {
            Action::Activate => self.activate(self.focused),
            Action::MoveFocus(Direction::Left | Direction::Previous) => self.step(false),
            Action::MoveFocus(Direction::Right | Direction::Next) => self.step(true),
            Action::MoveFocus(Direction::Down) => {
                self.scroll = self.scroll.saturating_add(1);
                AboutEffect::Changed
            }
            Action::MoveFocus(Direction::Up) if self.scroll > 0 => {
                self.scroll -= 1;
                AboutEffect::Changed
            }
            Action::Back | Action::Settings if self.licenses => {
                self.licenses = false;
                self.scroll = 0;
                AboutEffect::Changed
            }
            Action::Back | Action::Settings => AboutEffect::Close,
            _ => AboutEffect::None,
        }
    }

    /// The view knows how far it can scroll.
    pub fn limit_scroll(&mut self, max: u32) {
        self.scroll = self.scroll.min(max);
    }

    fn step(&mut self, right: bool) -> AboutEffect {
        let buttons = self.buttons();
        let at = buttons.iter().position(|b| *b == self.focused).unwrap_or(0);
        let next = if right {
            buttons.get(at + 1)
        } else {
            at.checked_sub(1).and_then(|i| buttons.get(i))
        };
        match next {
            Some(button) => {
                self.focused = *button;
                AboutEffect::Changed
            }
            None => AboutEffect::None,
        }
    }
}

/// The version an automatic check must announce: each one once (data-model.md
/// `update_notified_version`).
pub fn should_notify(
    result: &CheckResult,
    enabled: bool,
    last: Option<Version>,
) -> Option<Version> {
    match result {
        CheckResult::Newer(release) if enabled && last != Some(release.version) => {
            Some(release.version)
        }
        _ => None,
    }
}
