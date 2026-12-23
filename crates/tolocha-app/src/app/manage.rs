//! Several playlists and the settings (T101–T104, T106–T108): the playlist manager, editing,
//! deleting, background refresh, language, startup channel and hidden groups.

use std::collections::HashSet;
use std::sync::Arc;

use slint::ComponentHandle as _;
use tolocha_core::library::Loaded;
use tolocha_core::model::{GuideMode, LoadError, LoadOutcome, PlaylistId};
use tolocha_core::navigator::group_norm;
use tolocha_core::ports::{CancelToken, Clock, Store, StoredPlaylist};
use tolocha_core::refresh::announce_failure;
use tolocha_core::search::SearchIndex;
use tolocha_ui::FormBridge;
use tolocha_ui::Screen;
use tolocha_ui::controllers::confirm::{Confirm, ConfirmKind};
use tolocha_ui::controllers::notifications::Notice;
use tolocha_ui::controllers::playlist_form::PlaylistForm;
use tolocha_ui::controllers::playlists::{
    PlaylistRow, PlaylistsEffect, PlaylistsView, RowStatus, guide_status,
};
use tolocha_ui::controllers::settings::{GroupToggle, SettingsEffect, SettingsView};
use tolocha_ui::present;

use super::{Pending, SystemClock, Ui, View, post};

/// Hidden groups of a playlist; a read error shows every group.
pub(super) fn hidden_groups(store: &dyn Store, id: PlaylistId) -> HashSet<String> {
    store.hidden_groups(id).unwrap_or_else(|err| {
        log::warn!("could not read hidden groups: {err}");
        HashSet::new()
    })
}

impl Ui {
    fn stored_playlists(&self) -> Vec<StoredPlaylist> {
        self.services.library.playlists().unwrap_or_else(|err| {
            log::error!("could not read playlists: {err}");
            Vec::new()
        })
    }

    fn playlist_rows(&self) -> Vec<PlaylistRow> {
        let now = SystemClock.now();
        let shown = self.browse.as_ref().map(|s| s.playlist);
        self.stored_playlists()
            .into_iter()
            .map(|p| PlaylistRow {
                copy_of: self.copy_of(p.id),
                guide: guide_status(&p, self.guides.loading.contains(&p.id)),
                id: p.id,
                name: p.name.as_str().to_owned(),
                active: shown == Some(p.id),
                status: if self.refreshing.contains(&p.id) {
                    RowStatus::Updating
                } else if matches!(p.last_attempt, Some(LoadOutcome::Failed { .. })) {
                    RowStatus::Failed
                } else {
                    RowStatus::Ok
                },
                refresh: p.refresh,
                updated_minutes_ago: p
                    .last_success_at
                    .map(|at| u64::try_from((now.0 - at.0).max(0) / 60_000).unwrap_or(0)),
            })
            .collect()
    }

    /// The playlist switcher and manager (FR-009), from the top bar or the `L` key.
    pub(super) fn open_playlists(&mut self) {
        let view = PlaylistsView::new(self.playlist_rows());
        if let Some(app) = self.window() {
            present::playlists(&app, &view);
        }
        self.view = View::Playlists(view);
        self.set_screen(Screen::Playlists);
    }

    /// Updates the manager if it is open (a refresh finished, a playlist changed).
    pub(super) fn update_playlists(&mut self) {
        let rows = self.playlist_rows();
        let app = self.window();
        if let View::Playlists(view) = &mut self.view {
            view.set_rows(rows);
            if let Some(app) = app {
                present::playlists(&app, view);
            }
        }
    }

    pub(super) fn playlists_do(&mut self, f: impl FnOnce(&mut PlaylistsView) -> PlaylistsEffect) {
        let View::Playlists(view) = &mut self.view else {
            return;
        };
        match f(view) {
            PlaylistsEffect::None => {}
            PlaylistsEffect::Changed => {
                if let Some(app) = self.window()
                    && let View::Playlists(view) = &self.view
                {
                    present::playlists(&app, view);
                }
            }
            PlaylistsEffect::Activate(id) => self.switch_to(id),
            PlaylistsEffect::Add => {
                self.open_form();
                if let View::Form {
                    back_to_playlists, ..
                } = &mut self.view
                {
                    *back_to_playlists = true;
                }
            }
            PlaylistsEffect::Edit(id) => self.open_edit(id),
            PlaylistsEffect::RefreshNow(id) => {
                self.guides.forced.insert(id);
                self.refresh(id);
            }
            PlaylistsEffect::SetRefresh(id, policy) => {
                if let Err(err) = self.services.library.set_refresh(id, policy) {
                    log::warn!("could not change the refresh policy: {err}");
                }
                self.update_playlists();
            }
            PlaylistsEffect::Delete(id) => {
                let name = self
                    .stored_playlists()
                    .into_iter()
                    .find(|p| p.id == id)
                    .map(|p| p.name.as_str().to_owned())
                    .unwrap_or_default();
                self.confirm = Some(Pending {
                    kind: ConfirmKind::DeletePlaylist(name),
                    confirm: Confirm::default(),
                    playlist: Some(id),
                });
                self.show_notice();
            }
            PlaylistsEffect::Close => self.leave_secondary_view(),
        }
    }

    /// Back from the manager or the settings: to the playlist, or to the welcome screen.
    fn leave_secondary_view(&mut self) {
        if self.browse.is_some() {
            self.view = View::Browse;
            self.set_screen(Screen::Browse);
            if let (Some(app), Some(state)) = (self.window(), &self.browse) {
                present::browse(&app, &state.browse, &state.name);
            }
            self.guide_offer();
        } else {
            // The shown list may have been deleted from another device: show one of the
            // others, or the first screen if there is none.
            self.start();
        }
    }

    /// Makes `id` the active playlist and shows it from its saved copy (FR-009, FR-010).
    fn switch_to(&mut self, id: PlaylistId) {
        if let Err(err) = self.services.library.activate(id) {
            log::warn!("could not activate the playlist: {err}");
            return;
        }
        self.reload_settings();
        let Some(row) = self.stored_playlists().into_iter().find(|p| p.id == id) else {
            return;
        };
        let name = row.name.as_str().to_owned();
        match self.services.library.cached_snapshot(id) {
            Ok(Some(snapshot)) => self.show_browse(id, name, snapshot),
            Ok(None) | Err(_) => self.load_in_background(id, name),
        }
    }

    /// The library writes the settings too (active playlist): keep the copy in step.
    pub(super) fn reload_settings(&mut self) {
        match self.services.store.settings() {
            Ok(settings) => self.settings = settings,
            Err(err) => log::warn!("could not read settings: {err}"),
        }
    }

    fn open_edit(&mut self, id: PlaylistId) {
        let playlists = self.stored_playlists();
        let Some(row) = playlists.iter().find(|p| p.id == id) else {
            return;
        };
        let taken = playlists
            .iter()
            .filter(|p| p.id != id)
            .map(|p| p.name.uniqueness_key())
            .collect::<Vec<_>>();
        let form = PlaylistForm::edit(row, taken);
        if let Some(app) = self.window() {
            present::form(&app, &form, true);
            app.global::<FormBridge>()
                .set_copy_of(self.copy_of(id).into());
        }
        self.view = View::Form {
            form: Box::new(form),
            cancel: None,
            back_to_playlists: true,
        };
        self.set_screen(Screen::Form);
    }

    /// Saves the edit form; a new source is loaded in the background (FR-006).
    pub(super) fn submit_edit(&mut self) {
        let app = self.window();
        let View::Form { form, .. } = &mut self.view else {
            return;
        };
        let Some(id) = form.editing() else { return };
        let result = form.submit_edit();
        let Ok(edit) = result else {
            if let Some(app) = &app {
                present::form(app, form, false);
            }
            return;
        };
        let name = edit.name.clone();
        match self.services.library.edit(id, edit) {
            Ok(source_changed) => {
                if let Some(state) = self.browse.as_mut()
                    && state.playlist == id
                {
                    state.name = name;
                }
                self.update_logo_headers();
                if source_changed {
                    self.refresh(id);
                } else {
                    self.guide_changed(id);
                }
                self.open_playlists();
            }
            Err(err) => {
                log::warn!("could not save the playlist: {err}");
                form.edit_failed(&err);
                if let Some(app) = &app {
                    present::form(app, form, false);
                }
            }
        }
    }

    /// Deletes a playlist after confirmation; the most recently used one becomes active.
    pub(super) fn delete_playlist(&mut self, id: PlaylistId) {
        let next = match self.services.library.delete(id) {
            Ok(next) => next,
            Err(err) => {
                log::warn!("could not delete the playlist: {err}");
                return;
            }
        };
        self.reload_settings();
        let was_shown = self.browse.as_ref().is_some_and(|s| s.playlist == id);
        if was_shown {
            self.stop_playback();
            self.browse = None;
            match next {
                Some(next) => {
                    self.switch_to(next);
                }
                None => {
                    self.show_welcome();
                    return;
                }
            }
        }
        self.open_playlists();
    }

    /// Refreshes a playlist in the background; playback and navigation go on (FR-008).
    pub(super) fn refresh(&mut self, id: PlaylistId) {
        if !self.refreshing.insert(id) {
            return;
        }
        self.update_playlists();
        if !self.copy_of(id).is_empty()
            && let Ok(Some(list)) = self.services.changes.uid_of(id)
        {
            self.services.sharing.refresh_file(list);
        }
        let library = Arc::clone(&self.services.library);
        self.services.workers.run(move || {
            let result = library.load(id, &CancelToken::new(), &mut |_| {});
            post(move |ui| ui.on_refreshed(id, result));
        });
    }

    fn on_refreshed(&mut self, id: PlaylistId, result: Result<Loaded, LoadError>) {
        self.refreshing.remove(&id);
        match result {
            Ok(loaded) => {
                log::info!("playlist {} refreshed (changed: {})", id.0, loaded.changed);
                if loaded.changed {
                    self.publish(id, loaded.snapshot);
                }
            }
            Err(err) => {
                log::warn!("refreshing playlist {} failed: {err}", id.0);
                if announce_failure(&err) {
                    self.push_notices([Notice::RefreshFailed]);
                }
            }
        }
        if self.guides.forced.remove(&id) {
            self.guide_refresh_now(id);
        } else {
            self.guide_check();
        }
        self.update_playlists();
    }

    /// Swaps in a refreshed snapshot of the shown playlist without changing the view, and
    /// reconciles favorites and history with it.
    fn publish(&mut self, id: PlaylistId, snapshot: Arc<tolocha_core::snapshot::PlaylistSnapshot>) {
        let Some(state) = self.browse.as_mut() else {
            return;
        };
        if state.playlist != id {
            return;
        }
        state.browse.set_snapshot(Arc::clone(&snapshot));
        state.index = None;
        self.services.workers.run(move || {
            let index = Arc::new(SearchIndex::build(Arc::clone(&snapshot)));
            post(move |ui| {
                if let Some(state) = ui.browse.as_mut()
                    && Arc::ptr_eq(state.browse.snapshot(), &snapshot)
                {
                    state.index = Some(index);
                }
            });
        });
        self.refresh_personal();
        // Search results point into the old snapshot: run the query again on the new one.
        if let View::Search(view) = &self.view {
            let query = view.query().to_owned();
            self.search_do(|s| s.set_query(query));
        }
    }

    /// Refreshes what is due now and checks again later (FR-007).
    pub(super) fn check_refreshes(&mut self) {
        let playlists = self.stored_playlists();
        for id in self.scheduler.due(&playlists) {
            self.refresh(id);
        }
        slint::Timer::single_shot(self.scheduler.next_check(), || {
            super::with_ui(Ui::check_refreshes);
        });
    }

    pub(super) fn open_settings(&mut self) {
        let groups = self
            .browse
            .as_ref()
            .map(|state| {
                let hidden = state.browse.hidden();
                state
                    .browse
                    .snapshot()
                    .groups
                    .iter()
                    .filter(|g| !g.channel_range.is_empty())
                    .map(|g| {
                        let norm = group_norm(g);
                        GroupToggle {
                            hidden: hidden.contains(&norm),
                            norm,
                            name: g.name.clone(),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let view = SettingsView::new(
            self.settings.language,
            self.settings.startup_channel,
            groups,
        )
        .with_update_check(self.settings.update_check)
        .with_guide(self.browse.as_ref().map(|state| {
            self.stored_playlists().into_iter().any(|p| {
                p.id == state.playlist
                    && matches!(p.guide.mode, GuideMode::Auto | GuideMode::Custom)
            })
        }));
        self.present_settings(&view);
        self.view = View::Settings(view);
        self.set_screen(Screen::Settings);
    }

    fn present_settings(&self, view: &SettingsView) {
        if let Some(app) = self.window() {
            let name = self.browse.as_ref().map_or("", |s| s.name.as_str());
            present::settings(&app, view, name);
        }
    }

    pub(super) fn settings_do(&mut self, f: impl FnOnce(&mut SettingsView) -> SettingsEffect) {
        let View::Settings(view) = &mut self.view else {
            return;
        };
        let effect = f(view);
        match effect {
            SettingsEffect::None => return,
            SettingsEffect::Changed => {}
            SettingsEffect::Language(language) => {
                self.settings.language = language;
                if let Err(err) = slint::select_bundled_translation(language.code()) {
                    log::warn!("translation not selected: {err:?}");
                }
                self.save_settings();
            }
            SettingsEffect::Startup(startup) => {
                self.settings.startup_channel = startup;
                self.save_settings();
            }
            SettingsEffect::GroupHidden { norm, hidden } => self.set_group_hidden(&norm, hidden),
            SettingsEffect::UpdateCheck(on) => {
                self.settings.update_check = on;
                self.save_settings();
            }
            SettingsEffect::Guide(on) => {
                if let Some(id) = self.browse.as_ref().map(|s| s.playlist) {
                    if let Err(err) = self.services.library.set_guide_on(id, on) {
                        log::warn!("could not save the choice of guide: {err}");
                    }
                    self.guide_changed(id);
                }
            }
            SettingsEffect::OpenSharing => {
                self.open_sharing();
                return;
            }
            SettingsEffect::OpenBackup => {
                self.open_backup();
                return;
            }
            SettingsEffect::OpenAbout => {
                self.open_about();
                return;
            }
            SettingsEffect::Close => {
                self.leave_secondary_view();
                return;
            }
        }
        if let View::Settings(view) = &self.view {
            self.present_settings(view);
        }
    }

    pub(super) fn save_settings(&self) {
        if let Err(err) = self.services.store.save_settings(&self.settings) {
            log::warn!("could not save settings: {err}");
        }
    }

    /// Hides or shows a group of the shown playlist (FR-038).
    fn set_group_hidden(&mut self, norm: &str, hidden: bool) {
        let Some(state) = self.browse.as_mut() else {
            return;
        };
        if let Err(err) = self
            .services
            .store
            .set_group_hidden(state.playlist, norm, hidden)
        {
            log::warn!("could not save hidden group: {err}");
        }
        let groups = hidden_groups(&*self.services.store, state.playlist);
        state.browse.set_hidden(groups);
        state.models.reload(&state.browse);
    }
}
