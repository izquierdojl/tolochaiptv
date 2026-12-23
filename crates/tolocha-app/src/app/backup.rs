//! The "Backup" page (specification 005, block D). The controller decides; this module picks
//! files and reads or writes them on threads.

use std::sync::Arc;

use chrono::{Local, TimeZone};
use slint::ComponentHandle as _;
use tolocha_core::ports::Changed;
use tolocha_store::backup::{BackupError as StoreError, ImportMode, Opened, check_header};
use tolocha_ui::controllers::backup::{
    BackupEffect, BackupError, BackupFocus, BackupView, Outcome, Summary,
};
use tolocha_ui::controllers::settings::SettingsView;
use tolocha_ui::file_picker::NoPicker;
use tolocha_ui::present;
use tolocha_ui::{BackupBridge, BackupFocusKind, Screen};

use super::{Ui, View, post, sharing, with_ui};

fn problem(error: &StoreError) -> BackupError {
    match error {
        StoreError::NotABackup => BackupError::NotABackup,
        StoreError::NewerFormat => BackupError::NewerFormat,
        StoreError::WrongPasswordOrDamaged => BackupError::WrongPassword,
        StoreError::TooLarge => BackupError::TooLarge,
        StoreError::WeakPassword => BackupError::WeakPassword,
        StoreError::Io(err) => {
            log::warn!("backup failed: {err}");
            BackupError::Failed
        }
    }
}

/// The name proposed for a new copy (contracts/backup-format.md).
fn file_name() -> String {
    format!("TolochaIPTV-{}.tolocha", Local::now().format("%Y-%m-%d"))
}

pub(super) fn connect(app: &tolocha_ui::AppWindow) {
    let bridge = app.global::<BackupBridge>();
    bridge.on_password_edited(|text| {
        with_ui(|ui| ui.backup_edit(|v| v.set_password(text.as_str())));
    });
    bridge.on_again_edited(|text| {
        with_ui(|ui| ui.backup_edit(|v| v.set_again(text.as_str())));
    });
    bridge.on_field_clicked(|field| {
        post(move |ui| ui.backup_do(|v| v.focus(focus_of(field))));
    });
    bridge.on_clicked(|button| {
        with_ui(|ui| {
            ui.backup_do(|v| match focus_of(button) {
                BackupFocus::Export => v.start_export(),
                BackupFocus::Import => v.start_import(),
                BackupFocus::Show => v.toggle_show(),
                BackupFocus::Accept => match v.save() {
                    BackupEffect::None => v.open(),
                    effect => effect,
                },
                BackupFocus::Combine => v.combine(),
                BackupFocus::Replace => v.replace(),
                _ => v.cancel(),
            });
        });
    });
    // The window takes the focus back from the fields.
    bridge.on_release_focus({
        let weak = app.as_weak();
        move || {
            if let Some(app) = weak.upgrade() {
                app.invoke_release_focus();
            }
        }
    });
}

fn focus_of(kind: BackupFocusKind) -> BackupFocus {
    use BackupFocusKind as K;
    match kind {
        K::Export => BackupFocus::Export,
        K::Import => BackupFocus::Import,
        K::Password => BackupFocus::Password,
        K::Again => BackupFocus::Again,
        K::Show => BackupFocus::Show,
        K::Accept => BackupFocus::Accept,
        K::Combine => BackupFocus::Combine,
        K::Replace => BackupFocus::Replace,
        K::Cancel => BackupFocus::Cancel,
        K::Back => BackupFocus::Back,
    }
}

impl Ui {
    pub(super) fn open_backup(&mut self) {
        self.view = View::Backup(BackupView::new(self.settings.sharing));
        self.picked_backup = None;
        self.opened_backup = None;
        self.present_backup();
        self.set_screen(Screen::Backup);
    }

    pub(super) fn present_backup(&self) {
        if let (Some(app), View::Backup(view)) = (self.window(), &self.view) {
            present::backup(&app, view);
        }
    }

    /// Text typed: the page is not drawn again under the cursor.
    fn backup_edit(&mut self, f: impl FnOnce(&mut BackupView)) {
        if let View::Backup(view) = &mut self.view {
            f(view);
        }
    }

    pub(super) fn backup_do(&mut self, f: impl FnOnce(&mut BackupView) -> BackupEffect) {
        let View::Backup(view) = &mut self.view else {
            return;
        };
        match f(view) {
            BackupEffect::None => return,
            BackupEffect::Changed => {}
            BackupEffect::Close => {
                self.close_backup();
                return;
            }
            BackupEffect::Save { password } => self.export_backup(password),
            BackupEffect::ChooseFile => self.choose_backup(),
            BackupEffect::Open { password } => self.read_backup(password),
            BackupEffect::Import { replace } => self.import_backup(replace),
            BackupEffect::Discard => {
                self.picked_backup = None;
                self.opened_backup = None;
            }
        }
        self.present_backup();
    }

    /// The answer of a thread, if the page is still there.
    fn backup_answer(&mut self, f: impl FnOnce(&mut BackupView)) {
        if let View::Backup(view) = &mut self.view {
            f(view);
            self.present_backup();
        }
    }

    fn close_backup(&mut self) {
        self.picked_backup = None;
        self.opened_backup = None;
        // Opened from the first screen, there is nothing to go back to.
        if self.browse.is_none() {
            self.start();
            return;
        }
        self.open_settings();
        self.settings_do(SettingsView::focus_backup);
    }

    /// Shows the data as it is now, after it changed from outside the screens.
    fn after_import(&mut self, _changed: &Changed) {
        self.reload_settings();
        if let Err(err) = slint::select_bundled_translation(self.settings.language.code()) {
            log::warn!("translation not selected: {err:?}");
        }
        let page = std::mem::replace(&mut self.view, View::Loading);
        self.browse = None;
        self.start();
        // Back to the message, unless the lists still have to be read: then they are shown.
        if matches!(self.view, View::Browse) {
            self.view = page;
            self.set_screen(Screen::Backup);
        }
    }

    fn export_backup(&mut self, password: String) {
        let picker = Arc::clone(&self.services.picker);
        let backups = self.services.backups.clone();
        let name = self
            .settings
            .device_name
            .clone()
            .unwrap_or_else(sharing::default_name);
        self.services.workers.run(move || {
            let sink = match picker.save_backup(&file_name()) {
                Ok(Some(sink)) => sink,
                Ok(None) => {
                    post(|ui| ui.backup_answer(BackupView::abandoned));
                    return;
                }
                Err(NoPicker) => {
                    post(|ui| ui.backup_answer(|v| v.failed(BackupError::NoPicker)));
                    return;
                }
            };
            let mut sink = sink;
            let result = backups
                .export(&password, &name, env!("CARGO_PKG_VERSION"), &mut sink)
                .and_then(|report| {
                    sink.commit()?;
                    Ok(report)
                });
            post(move |ui| {
                ui.backup_answer(|v| match result {
                    Ok(report) => v.finished(Outcome::Saved {
                        without_content: report.without_content,
                    }),
                    Err(err) => v.failed(problem(&err)),
                });
            });
        });
    }

    fn choose_backup(&mut self) {
        let picker = Arc::clone(&self.services.picker);
        self.services.workers.run(move || {
            let picked = match picker.pick_backup() {
                Ok(Some(picked)) => picked,
                Ok(None) => return,
                Err(NoPicker) => {
                    post(|ui| ui.backup_answer(|v| v.failed(BackupError::NoPicker)));
                    return;
                }
            };
            // What is not a backup is said before asking for a password.
            let header = std::fs::File::open(&picked.path)
                .map_err(StoreError::from)
                .and_then(|mut file| check_header(&mut file));
            post(move |ui| match header {
                Ok(()) => {
                    ui.picked_backup = Some(Arc::new(picked));
                    ui.backup_answer(BackupView::chosen);
                }
                Err(err) => ui.backup_answer(|v| v.failed(problem(&err))),
            });
        });
    }

    fn read_backup(&mut self, password: String) {
        let Some(picked) = self.picked_backup.clone() else {
            return;
        };
        let backups = self.services.backups.clone();
        let language = self.settings.language.code();
        self.services.workers.run(move || {
            let opened = std::fs::File::open(&picked.path)
                .map_err(StoreError::from)
                .and_then(|mut file| backups.open(&mut file, &password));
            post(move |ui| match opened {
                Ok(opened) => {
                    let summary = summary(&opened, language);
                    ui.opened_backup = Some(opened);
                    ui.backup_answer(|v| v.opened(summary));
                }
                Err(err) => ui.backup_answer(|v| v.failed(problem(&err))),
            });
        });
    }

    fn import_backup(&mut self, replace: bool) {
        let Some(opened) = self.opened_backup.take() else {
            return;
        };
        self.picked_backup = None;
        let backups = self.services.backups.clone();
        let mode = if replace {
            ImportMode::Replace
        } else {
            ImportMode::Combine
        };
        self.services.workers.run(move || {
            let result = backups.apply(opened, mode);
            post(move |ui| match result {
                Ok(changed) => {
                    ui.after_import(&changed);
                    ui.backup_answer(|v| v.finished(Outcome::Imported));
                }
                Err(err) => ui.backup_answer(|v| v.failed(problem(&err))),
            });
        });
    }
}

fn summary(opened: &Opened, language: &str) -> Summary {
    let summary = opened.summary();
    let format = if language == "es" {
        "%d/%m/%Y %H:%M"
    } else {
        "%m/%d/%Y %H:%M"
    };
    let date = i64::try_from(summary.created_at)
        .ok()
        .and_then(|ms| Local.timestamp_millis_opt(ms).single())
        .map(|at| at.format(format).to_string())
        .unwrap_or_default();
    Summary {
        device_name: summary.device_name,
        date,
        lists: summary.lists,
        without_content: summary.without_content,
    }
}
