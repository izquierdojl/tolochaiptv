//! The "About" page and the check for new versions (specification 005, block C). The
//! controller decides; this module does the network, the disk and the system calls on threads.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Local, TimeZone};
use tolocha_core::model::Timestamp;
use tolocha_core::ports::{CancelToken, Clock};
use tolocha_core::release::{self, Apk, CheckResult, Version};
use tolocha_ui::controllers::about::{About, AboutEffect, AboutState, should_notify};
use tolocha_ui::controllers::notifications::Notice;
use tolocha_ui::controllers::settings::SettingsView;
use tolocha_ui::present;
use tolocha_ui::{AboutBridge, AboutButtonKind, Screen};

use super::{SystemClock, Ui, View, post, with_ui};

/// Where the package of a new version waits until the system installer takes it (FR-041).
pub(super) fn package_path(cache: &std::path::Path) -> PathBuf {
    cache.join("updates").join("update.apk")
}

/// The page refreshes this often at most while a package arrives.
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

fn date_text(at: Option<Timestamp>) -> String {
    at.and_then(|at| Local.timestamp_millis_opt(at.as_millis()).single())
        .map(|at| at.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

pub(super) fn connect(app: &tolocha_ui::AppWindow) {
    use slint::ComponentHandle;
    use tolocha_ui::controllers::about::AboutButton;

    let bridge = app.global::<AboutBridge>();
    bridge.on_button_clicked(|button| {
        let button = match button {
            AboutButtonKind::Check => AboutButton::Check,
            AboutButtonKind::Update => AboutButton::Update,
            AboutButtonKind::Cancel => AboutButton::Cancel,
            AboutButtonKind::Project => AboutButton::Project,
            AboutButtonKind::Licenses => AboutButton::Licenses,
        };
        with_ui(|ui| ui.about_do(|a| a.activate(button)));
    });
    bridge.on_close(|| with_ui(|ui| ui.about_do(|_| AboutEffect::Close)));
    // Reported while the view is laid out: applied once the interface is free again.
    bridge.on_scroll_limit(|steps| {
        post(move |ui| {
            ui.about.limit_scroll(u32::try_from(steps).unwrap_or(0));
            ui.present_about();
        });
    });
}

impl Ui {
    /// Removes a package left behind and checks for a new version if the user asked for it.
    pub(super) fn start_updates(&mut self) {
        let _ = std::fs::remove_file(package_path(&self.services.cache));
        if let Some(app) = self.window() {
            let system = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
            present::about_fixed(&app, &system);
        }
        let now = SystemClock.now();
        if release::check_due(
            self.settings.update_check,
            self.settings.update_checked_at,
            now,
        ) {
            self.check_version();
        }
    }

    fn check_version(&self) {
        let fetcher = Arc::clone(&self.services.releases);
        // A thread of its own: the workers are for what the user waits for.
        std::thread::spawn(move || {
            let result = release::check(&*fetcher, Version::current());
            post(move |ui| ui.version_checked(result));
        });
    }

    fn version_checked(&mut self, result: CheckResult) {
        let now = SystemClock.now();
        self.settings.update_checked_at = Some(now);
        let announce = should_notify(
            &result,
            self.settings.update_check,
            self.settings.update_notified_version,
        );
        // On the page itself there is nothing to announce.
        if let Some(version) = announce {
            self.settings.update_notified_version = Some(version);
            if !matches!(self.view, View::About) {
                self.push_notices([Notice::UpdateAvailable]);
            }
        }
        self.save_settings();
        // An automatic check that failed says nothing on the page unless it was asked there.
        let asked = *self.about.state() == AboutState::Checking;
        if asked || !matches!(result, CheckResult::Failed(_)) {
            self.about.checked(result, now);
            self.present_about();
        }
    }

    /// The page, opened from Settings.
    pub(super) fn open_about(&mut self) {
        self.view = View::About;
        self.present_about();
        self.set_screen(Screen::About);
    }

    fn present_about(&self) {
        if let Some(app) = self.window() {
            let checked = self.about.checked_at().or(self.settings.update_checked_at);
            present::about(&app, &self.about, &date_text(checked));
        }
    }

    pub(super) fn about_do(&mut self, f: impl FnOnce(&mut About) -> AboutEffect) {
        if !matches!(self.view, View::About) {
            return;
        }
        match f(&mut self.about) {
            AboutEffect::None => return,
            AboutEffect::Changed => {}
            AboutEffect::Check => self.check_version(),
            AboutEffect::Download(apk) => self.download_update(apk),
            AboutEffect::Cancel => self.update_cancel.cancel(),
            AboutEffect::OpenPermission => self.services.installer.open_permission(),
            AboutEffect::OpenLink(url) => {
                self.about.open_link(&*self.services.links, &url);
            }
            AboutEffect::Close => {
                self.open_settings();
                self.settings_do(SettingsView::focus_about);
                return;
            }
        }
        self.present_about();
    }

    /// Downloads the package and hands it to the system installer; the file is deleted as
    /// soon as the installer has it, and on any failure (FR-041).
    fn download_update(&mut self, apk: Apk) {
        self.update_cancel = CancelToken::new();
        let cancel = self.update_cancel.clone();
        let fetcher = Arc::clone(&self.services.packages);
        let installer = Arc::clone(&self.services.installer);
        let path = package_path(&self.services.cache);
        std::thread::spawn(move || {
            let mut shown = Instant::now();
            let result = release::download(&*fetcher, &apk, &path, &cancel, &mut |done| {
                if shown.elapsed() >= PROGRESS_EVERY {
                    shown = Instant::now();
                    post(move |ui| {
                        ui.about.progress(done);
                        ui.present_about();
                    });
                }
            });
            let ok = result.is_ok();
            post(move |ui| {
                ui.about.downloaded(result);
                ui.present_about();
            });
            if ok {
                let outcome = installer.install(&path, &apk);
                let _ = std::fs::remove_file(&path);
                post(move |ui| {
                    ui.about.installed(outcome);
                    ui.present_about();
                });
            }
        });
    }
}
