//! The "Sharing" page and what arrives from other devices (specification 005, block B). The
//! network lives in `tolocha-sync`; database reads and anything that waits run on threads.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use chrono::{Local, TimeZone};
use slint::ComponentHandle as _;
use tolocha_core::model::{Language, PlaylistId};
use tolocha_core::ports::Changed;
use tolocha_core::sync::clock::DeviceId;
use tolocha_sync::{Error, Event, Found, Problem, Sharing};
use tolocha_ui::controllers::settings::SettingsView;
use tolocha_ui::controllers::sharing::{
    DeviceRow, Group, SharingEffect, SharingPage, SharingProblem, SharingView,
};
use tolocha_ui::present;
use tolocha_ui::{Screen, SharingBridge, SharingFocusKind};

use super::{Ui, View, manage, personal, post, with_ui};

/// What the application keeps about sharing.
#[derive(Default)]
pub(super) struct SharingState {
    group: Group,
    /// Devices showing a code, as listed on the page.
    found: Vec<Found>,
    /// The lists received from another device, with its name.
    copies: HashMap<PlaylistId, String>,
    /// A status is being read; another is wanted after it.
    reading: bool,
    stale: bool,
    /// The shown playlist was deleted elsewhere while playing.
    pub removed_shown: bool,
    /// Just started: what the others know may still be on its way.
    catching_up: bool,
    /// The video waiting for it.
    waiting: Option<u32>,
    wait_timer: slint::Timer,
    search_timer: slint::Timer,
    /// On screen, or going to be. Held while starting or stopping, so that a quick return to
    /// the application does not end up with nothing running.
    on_screen: Arc<Mutex<bool>>,
}

/// How long a video waits for the others just after starting, and closing for them to confirm
/// (FR-059, FR-060).
const WAIT_LIMIT: Duration = Duration::from_secs(2);
/// When to stop expecting news from the others after starting.
const CATCH_UP_LIMIT: Duration = Duration::from_secs(10);
/// A search with nobody after this long says what to check (FR-062).
const SEARCH_HINT: Duration = Duration::from_secs(10);

fn lock(on_screen: &Mutex<bool>) -> std::sync::MutexGuard<'_, bool> {
    on_screen.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The name of this device until the user gives it one.
pub(crate) fn default_name() -> String {
    let read = |command: &str, args: &[&str]| {
        std::process::Command::new(command)
            .args(args)
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
    };
    let name = if cfg!(target_os = "android") {
        read("getprop", &["ro.product.model"])
    } else {
        std::env::var("COMPUTERNAME")
            .ok()
            .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
    };
    name.map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| std::env::consts::OS.to_owned())
}

/// Events come from the network threads.
pub(crate) fn on_event(event: Event) {
    post(move |ui| ui.sharing_event(event));
}

pub(super) fn connect(app: &tolocha_ui::AppWindow) {
    let bridge = app.global::<SharingBridge>();
    bridge.on_clicked(|button, index| {
        use SharingFocusKind as K;
        let index = usize::try_from(index).unwrap_or(0);
        with_ui(|ui| {
            ui.sharing_do(|v| {
                use tolocha_ui::controllers::sharing::Then;
                match button {
                    K::Show | K::Add => v.start(Then::Show),
                    K::Enter => v.start(Then::Enter),
                    K::Back | K::Cancel => v.cancel(),
                    K::Accept | K::Save => v.accept(),
                    K::Found => v.choose(index),
                    K::Key => v.press(index),
                    K::Remove => v.ask_remove(index),
                    K::SyncNow => SharingEffect::SyncNow,
                    K::Rename => v.ask_rename(),
                    K::Leave => v.ask_leave(),
                    K::Name => SharingEffect::None,
                }
            });
        });
    });
    bridge.on_name_edited(|text| {
        with_ui(|ui| {
            if let View::Sharing(view) = &mut ui.view {
                view.set_new_name(text.as_str());
            }
        });
    });
    bridge.on_name_clicked(|| post(|ui| ui.sharing_do(SharingView::focus_name)));
    bridge.on_release_focus({
        let weak = app.as_weak();
        move || {
            if let Some(app) = weak.upgrade() {
                app.invoke_release_focus();
            }
        }
    });
}

impl Ui {
    fn sharing(&self) -> Sharing {
        self.services.sharing.clone()
    }

    fn device_name(&self) -> String {
        self.settings
            .device_name
            .clone()
            .unwrap_or_else(default_name)
    }

    /// Shares from the start if the user had turned it on.
    pub(super) fn start_sharing(&mut self) {
        if self.settings.sharing {
            self.resume_sharing();
            self.update_multicast();
        }
        // Also without sharing: the lists received once are still copies.
        self.read_sharing_status();
    }

    /// Closing: the last changes leave before the connections do.
    pub(super) fn shutdown_sharing(&mut self) {
        if self.settings.sharing {
            // The window is closed already: nobody sees this wait.
            self.services.sharing.close(WAIT_LIMIT);
        }
    }

    /// Back on screen (Android).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(super) fn foreground(&mut self) {
        if self.settings.sharing {
            self.resume_sharing();
        }
    }

    fn resume_sharing(&mut self) {
        let sharing = self.sharing();
        let on_screen = Arc::clone(&self.sharing_state.on_screen);
        *lock(&on_screen) = true;
        self.sharing_state.catching_up = true;
        // Its own thread: it waits for the network.
        std::thread::spawn(move || {
            {
                let on_screen = lock(&on_screen);
                if !*on_screen {
                    return;
                }
                sharing.start();
            }
            sharing.catch_up(CATCH_UP_LIMIT);
            post(Ui::caught_up);
        });
    }

    /// No longer on screen (Android): the last changes leave before the connections close.
    pub(super) fn suspend_sharing(&mut self) {
        let sharing = self.sharing();
        let on_screen = Arc::clone(&self.sharing_state.on_screen);
        *lock(&on_screen) = false;
        // Its own thread: it waits for the network.
        std::thread::spawn(move || {
            sharing.flush(WAIT_LIMIT);
            let on_screen = lock(&on_screen);
            if !*on_screen {
                sharing.stop();
            }
        });
    }

    /// `true` if a video has to wait for what the other devices know of it; it is remembered.
    pub(super) fn wait_for_others(&mut self, channel: u32) -> bool {
        if !self.sharing_state.catching_up {
            return false;
        }
        self.sharing_state.waiting = Some(channel);
        self.sharing_state
            .wait_timer
            .start(slint::TimerMode::SingleShot, WAIT_LIMIT, || {
                with_ui(Ui::caught_up);
            });
        true
    }

    fn caught_up(&mut self) {
        self.sharing_state.catching_up = false;
        self.sharing_state.wait_timer.stop();
        if let Some(channel) = self.sharing_state.waiting.take()
            && matches!(&self.view, View::Player(s) if s.player.channel() == channel)
        {
            self.start_channel(channel);
        }
    }

    /// Listens for announcements only while they are of use.
    fn update_multicast(&self) {
        let looking = matches!(&self.view, View::Sharing(v)
            if matches!(v.page(), SharingPage::Search | SharingPage::EnterCode | SharingPage::Joining));
        crate::platform::set_multicast(self.settings.sharing || looking);
    }

    pub(super) fn open_sharing(&mut self) {
        let mut group = self.sharing_state.group.clone();
        group.in_group = self.settings.sharing;
        self.view = View::Sharing(SharingView::new(&self.device_name(), group));
        self.present_sharing();
        self.set_screen(Screen::Sharing);
        self.read_sharing_status();
    }

    fn present_sharing(&self) {
        if let (Some(app), View::Sharing(view)) = (self.window(), &self.view) {
            present::sharing(&app, view);
        }
    }

    pub(super) fn sharing_do(&mut self, f: impl FnOnce(&mut SharingView) -> SharingEffect) {
        let View::Sharing(view) = &mut self.view else {
            return;
        };
        match f(view) {
            SharingEffect::None => return,
            SharingEffect::Changed => {}
            SharingEffect::Close => {
                self.sharing().stop_search();
                // Opened from the first screen, there are no settings to go back to.
                if self.browse.is_none() {
                    self.start();
                    self.update_multicast();
                    return;
                }
                self.open_settings();
                self.settings_do(SettingsView::focus_sharing);
                return;
            }
            SharingEffect::ShowCode => {
                let sharing = self.sharing();
                self.services.workers.run(move || {
                    let code = sharing.show_code();
                    post(move |ui| ui.code_shown(code));
                });
            }
            SharingEffect::CancelCode => self.sharing().cancel_code(),
            SharingEffect::Search => {
                self.sharing_state.found.clear();
                self.sharing().search();
                self.sharing_state.search_timer.start(
                    slint::TimerMode::SingleShot,
                    SEARCH_HINT,
                    || with_ui(|ui| ui.sharing_answer(SharingView::search_takes_long)),
                );
            }
            SharingEffect::StopSearch => self.sharing().stop_search(),
            SharingEffect::Join { found, code } => self.join_group(found, code),
            SharingEffect::Remove(id) => {
                let sharing = self.sharing();
                self.services.workers.run(move || {
                    if let Err(err) = sharing.remove(DeviceId(id)) {
                        log::warn!("could not remove the device: {err}");
                    }
                });
            }
            SharingEffect::Leave => {
                self.set_sharing(false);
                let sharing = self.sharing();
                self.services.workers.run(move || {
                    if let Err(err) = sharing.leave() {
                        log::warn!("could not stop sharing: {err}");
                    }
                });
            }
            SharingEffect::SyncNow => self.sharing().sync_now(),
            SharingEffect::Rename(name) => {
                self.settings.device_name = Some(name.clone());
                self.save_settings();
                let sharing = self.sharing();
                self.services.workers.run(move || {
                    if let Err(err) = sharing.set_name(&name) {
                        log::warn!("could not change the name: {err}");
                    }
                });
            }
        }
        self.present_sharing();
        self.update_multicast();
    }

    fn set_sharing(&mut self, on: bool) {
        if self.settings.sharing != on {
            self.settings.sharing = on;
            self.save_settings();
        }
        self.update_multicast();
    }

    /// Something from a thread for the page, if it is still there.
    fn sharing_answer(&mut self, f: impl FnOnce(&mut SharingView)) {
        if let View::Sharing(view) = &mut self.view {
            f(view);
            self.present_sharing();
        }
    }

    fn code_shown(&mut self, code: Result<String, Error>) {
        match code {
            Ok(code) => {
                self.set_sharing(true);
                self.sharing_answer(|v| v.code_ready(&code));
            }
            Err(err) => {
                log::warn!("could not show a code: {err}");
                self.sharing_answer(|v| {
                    v.cancel();
                });
            }
        }
    }

    fn join_group(&mut self, found: usize, code: String) {
        let Some(found) = self.sharing_state.found.get(found).cloned() else {
            self.sharing_answer(|v| v.join_failed(SharingProblem::Failed));
            return;
        };
        let sharing = self.sharing();
        let changes = self.services.changes.clone();
        self.services.workers.run(move || {
            // Kept as it was before mixing it with the data of others.
            if let Err(err) = changes.copy_database("tolocha.sqlite.before-join") {
                log::warn!("could not copy the database before joining: {err}");
                post(|ui| ui.sharing_answer(|v| v.join_failed(SharingProblem::Failed)));
                return;
            }
            sharing.join(found.address, &code);
        });
    }

    fn sharing_event(&mut self, event: Event) {
        match event {
            Event::State => self.read_sharing_status(),
            Event::Changed(changed) => {
                self.apply_external_change(&changed);
                self.read_sharing_status();
            }
            Event::CodeUsed => {
                self.sharing_answer(|v| v.code_over(true));
                self.read_sharing_status();
            }
            Event::CodeExpired => self.sharing_answer(|v| v.code_over(false)),
            Event::Waiting(found) => {
                let names = found.iter().map(|f| f.name.clone()).collect();
                self.sharing_state.found = found;
                self.sharing_answer(|v| v.set_found(names));
            }
            Event::Joined => {
                self.set_sharing(true);
                self.sharing_answer(SharingView::joined);
                self.read_sharing_status();
            }
            Event::JoinFailed(err) => {
                log::info!("could not join: {err}");
                let problem = match err {
                    Error::WrongCode => SharingProblem::WrongCode,
                    Error::Incompatible => SharingProblem::Incompatible,
                    _ => SharingProblem::Failed,
                };
                self.sharing_answer(|v| v.join_failed(problem));
            }
            Event::RefreshRequested(list) => {
                let changes = self.services.changes.clone();
                self.services.workers.run(move || {
                    if let Ok(Some(id)) = changes.playlist_of(list) {
                        post(move |ui| ui.refresh(id));
                    }
                });
            }
        }
    }

    /// Reads who is in the group, one read at a time.
    pub(super) fn read_sharing_status(&mut self) {
        if std::mem::replace(&mut self.sharing_state.reading, true) {
            self.sharing_state.stale = true;
            return;
        }
        let sharing = self.sharing();
        let changes = self.services.changes.clone();
        let language = self.settings.language;
        let shares = self.settings.sharing || matches!(self.view, View::Sharing(_));
        self.services.workers.run(move || {
            // Without sharing, the secret store is not asked for anything.
            let status = if shares {
                sharing.status()
            } else {
                Ok(tolocha_sync::Status::default())
            };
            let copies = changes.copies();
            post(move |ui| ui.sharing_read(status, copies, language));
        });
    }

    fn sharing_read(
        &mut self,
        status: Result<tolocha_sync::Status, Error>,
        copies: Result<HashMap<PlaylistId, String>, tolocha_core::ports::StoreError>,
        language: Language,
    ) {
        self.sharing_state.reading = false;
        if std::mem::take(&mut self.sharing_state.stale) {
            self.read_sharing_status();
        }
        if let Ok(copies) = copies
            && copies != self.sharing_state.copies
        {
            self.sharing_state.copies = copies;
            self.update_playlists();
        }
        let status = match status {
            Ok(status) => status,
            Err(err) => {
                log::warn!("could not read the sharing status: {err}");
                return;
            }
        };
        let format = if language == Language::Es {
            "%d/%m %H:%M"
        } else {
            "%m/%d %H:%M"
        };
        let group = Group {
            in_group: status.in_group,
            pending: status.pending,
            problem: status.problem.map(|p| match p {
                Problem::Incompatible => SharingProblem::Incompatible,
                Problem::Removed => SharingProblem::Removed,
                Problem::Network => SharingProblem::Network,
            }),
            devices: status
                .devices
                .into_iter()
                .map(|d| DeviceRow {
                    id: d.device.0,
                    name: d.name,
                    connected: d.connected,
                    last_contact: d
                        .last_contact
                        .and_then(|at| Local.timestamp_millis_opt(at.as_millis()).single())
                        .map(|at| at.format(format).to_string())
                        .unwrap_or_default(),
                })
                .collect(),
        };
        // Taken out from elsewhere: nothing is shared any more.
        if !group.in_group && group.problem == Some(SharingProblem::Removed) {
            self.set_sharing(false);
        }
        self.sharing_state.group = group.clone();
        self.sharing_answer(|v| {
            // A wrong code or an expired one is the page's own news.
            let mut group = group;
            group.problem = group.problem.or(v.group().problem);
            v.set_group(group);
        });
    }

    /// The device a list was received from; empty for one of this device.
    pub(super) fn copy_of(&self, id: PlaylistId) -> String {
        self.sharing_state
            .copies
            .get(&id)
            .cloned()
            .unwrap_or_default()
    }

    /// Shows what arrived from elsewhere: only what it touches, without moving the focus or
    /// stopping what is playing (FR-033).
    pub(super) fn apply_external_change(&mut self, changed: &Changed) {
        if !changed.lists.is_empty() || !changed.removed.is_empty() {
            self.reload_settings();
        }
        let shown = self.browse.as_ref().map(|s| s.playlist);
        match shown {
            Some(id) if changed.removed.contains(&id) => {
                if matches!(self.view, View::Player(_)) {
                    self.sharing_state.removed_shown = true;
                } else {
                    self.drop_removed_list();
                }
            }
            Some(id) => {
                if changed.lists.contains(&id) {
                    // Its address or its file may be another one.
                    self.refresh(id);
                }
                if changed.favorites.contains(&id)
                    || changed.history.contains(&id)
                    || changed.hidden_groups.contains(&id)
                {
                    self.reload_personal(id, changed.hidden_groups.contains(&id));
                }
                if changed.history.contains(&id) {
                    self.reload_progress(id);
                }
            }
            // The first list of a new device.
            None if !changed.lists.is_empty() && matches!(self.view, View::Welcome) => {
                self.start();
            }
            None => {}
        }
        self.update_playlists();
    }

    fn reload_personal(&mut self, id: PlaylistId, groups_too: bool) {
        let Some(state) = self.browse.as_mut() else {
            return;
        };
        (state.favorites, state.history) = personal::load(&*self.services.store, id);
        if groups_too {
            state
                .browse
                .set_hidden(manage::hidden_groups(&*self.services.store, id));
        }
        self.refresh_personal();
    }

    /// The list on screen no longer exists: show another one, or the first screen.
    pub(super) fn drop_removed_list(&mut self) {
        self.sharing_state.removed_shown = false;
        self.browse = None;
        // On the other pages the user stays: leaving them shows what there is.
        if matches!(self.view, View::Browse | View::Loading | View::Search(_)) {
            self.start();
        }
    }
}
