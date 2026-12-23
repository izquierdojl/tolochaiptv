//! Favorites and history of the shown playlist (T090–T093, T096–T098): loading, reconciling
//! against the current snapshot, persisting every change, the context menu and the
//! "Borrar historial" confirmation.

use tolocha_core::favorites::{FavoriteState, Favorites};
use tolocha_core::history::{self, History};
use tolocha_core::identity::{self, ChannelKey};
use tolocha_core::model::PlaylistId;
use tolocha_core::ports::{Clock, Store};
use tolocha_core::snapshot::PlaylistSnapshot;
use tolocha_ui::controllers::browse::{Entry, Target};
use tolocha_ui::controllers::confirm::{Confirm, ConfirmEffect, ConfirmKind};
use tolocha_ui::controllers::context_menu::{ContextMenu, MenuEffect, MenuItem};
use tolocha_ui::controllers::startup::{StartupAction, startup_action};
use tolocha_ui::input::Action;
use tolocha_ui::present;

use super::{Pending, SystemClock, Ui};

/// Favorites and history of a playlist; a read error shows them empty rather than failing.
pub(super) fn load(store: &dyn Store, id: PlaylistId) -> (Favorites, History) {
    let favorites = store.favorites(id).unwrap_or_else(|err| {
        log::warn!("could not read favorites: {err}");
        Vec::new()
    });
    let history = store.history(id).unwrap_or_else(|err| {
        log::warn!("could not read history: {err}");
        Vec::new()
    });
    (Favorites::new(id, favorites), History::new(id, history))
}

fn favorite_entries(favorites: &Favorites, snapshot: &PlaylistSnapshot) -> Vec<Entry> {
    favorites
        .items()
        .iter()
        .zip(favorites.resolve(snapshot))
        .map(|(f, state)| match state {
            FavoriteState::Available(index) => entry(snapshot, &f.key, index),
            FavoriteState::NotAvailable => Entry {
                key: f.key.clone(),
                name: f.last_known_name.clone(),
                channel: None,
            },
        })
        .collect()
}

fn history_entries(history: &History, snapshot: &PlaylistSnapshot) -> Vec<Entry> {
    history
        .entries()
        .iter()
        .map(|e| match identity::resolve(snapshot, &e.key) {
            Some(index) => entry(snapshot, &e.key, index),
            None => Entry {
                key: e.key.clone(),
                name: e.last_known_name.clone(),
                channel: None,
            },
        })
        .collect()
}

fn entry(snapshot: &PlaylistSnapshot, key: &ChannelKey, index: u32) -> Entry {
    Entry {
        key: key.clone(),
        name: snapshot
            .channel(index)
            .map(|c| c.name.clone())
            .unwrap_or_default(),
        channel: Some(index),
    }
}

impl Ui {
    /// Reconciles favorites and history with the current snapshot and shows them.
    pub(super) fn refresh_personal(&mut self) {
        let Some(app) = self.window() else { return };
        let Some(state) = self.browse.as_mut() else {
            return;
        };
        let snapshot = std::sync::Arc::clone(state.browse.snapshot());
        if state.favorites.refresh_names(&snapshot) {
            save_favorites(&*self.services.store, &state.favorites);
        }
        state.browse.set_specials(
            favorite_entries(&state.favorites, &snapshot),
            history_entries(&state.history, &snapshot),
        );
        state.models.reload(&state.browse);
        present::browse(&app, &state.browse, &state.name);
    }

    /// At start-up: "Continuar: <canal>" with the last watched channel (FR-031), or play it
    /// right away when the startup channel is "Último visto" (FR-037).
    pub(super) fn offer_resume(&mut self) {
        let Some(app) = self.window() else { return };
        let Some(state) = self.browse.as_mut() else {
            return;
        };
        let last = state.history.last().and_then(|last| {
            let snapshot = state.browse.snapshot();
            identity::resolve(snapshot, &last.key).map(|i| entry(snapshot, &last.key, i))
        });
        match startup_action(self.settings.startup_channel, last) {
            StartupAction::Nothing => {}
            StartupAction::Offer(entry) => state.browse.set_resume(Some(entry)),
            StartupAction::Play(channel) => {
                state.browse.reveal(channel);
                state.models.group_changed(&state.browse);
                present::browse(&app, &state.browse, &state.name);
                self.play(channel);
                return;
            }
        }
        present::browse(&app, &state.browse, &state.name);
    }

    /// Records a played channel in the history (FR-030): the session reports it once the first
    /// frame is shown (`PlaybackEvent::Played`).
    pub(super) fn on_played(&mut self, key: ChannelKey, name: &str) {
        let Some(state) = self.browse.as_mut() else {
            return;
        };
        let now = SystemClock.now();
        state.history.record(key.clone(), name, now);
        if let Err(err) = self
            .services
            .store
            .record_play(state.playlist, &key, name, now)
        {
            log::warn!("could not save history: {err}");
        }
        self.refresh_personal();
    }

    pub(super) fn toggle_favorite(&mut self, key: ChannelKey, name: &str) {
        let Some(state) = self.browse.as_mut() else {
            return;
        };
        state.favorites.toggle(key, name);
        save_favorites(&*self.services.store, &state.favorites);
        self.refresh_personal();
    }

    pub(super) fn reorder_favorites(&mut self, keys: &[ChannelKey]) {
        let Some(state) = self.browse.as_mut() else {
            return;
        };
        state.favorites.reorder(keys);
        save_favorites(&*self.services.store, &state.favorites);
        self.refresh_personal();
    }

    pub(super) fn open_menu(&mut self, target: Target) {
        let Some(state) = self.browse.as_ref() else {
            return;
        };
        let is_favorite = state.browse.is_favorite(&target.key);
        let count = state.favorites.items().len();
        let video = self.video_items(&target);
        let schedule = target.channel.is_some_and(|c| self.guide_has(c));
        self.menu = ContextMenu::for_row(target, is_favorite, count, video, schedule);
        if let Some(app) = self.window() {
            present::menu(&app, self.menu.as_ref());
        }
    }

    pub(super) fn menu_do(&mut self, f: impl FnOnce(&mut ContextMenu) -> MenuEffect) {
        let Some(menu) = self.menu.as_mut() else {
            return;
        };
        let effect = f(menu);
        let target = menu.target().clone();
        match effect {
            MenuEffect::None => return,
            MenuEffect::Changed => {}
            MenuEffect::Close => self.menu = None,
            MenuEffect::Chosen(item) => {
                self.menu = None;
                if let Some(app) = self.window() {
                    present::menu(&app, None);
                }
                match item {
                    MenuItem::AddFavorite | MenuItem::RemoveFavorite => {
                        self.toggle_favorite(target.key, &target.name);
                    }
                    MenuItem::Move => self.browse_select(|b| b.start_move()),
                    MenuItem::Schedule => {
                        if let Some(channel) = target.channel {
                            self.open_schedule(channel);
                        }
                    }
                    MenuItem::FromStart => {
                        if let Some(channel) = target.channel {
                            self.play_from_start(channel);
                        }
                    }
                    MenuItem::MarkWatched => self.mark_video(&target, true),
                    MenuItem::MarkUnwatched => self.mark_video(&target, false),
                    MenuItem::ClearHistory => self.ask_clear_history(),
                }
                return;
            }
        }
        if let Some(app) = self.window() {
            present::menu(&app, self.menu.as_ref());
        }
    }

    pub(super) fn ask_clear_history(&mut self) {
        self.confirm = Some(Pending {
            kind: ConfirmKind::ClearHistory,
            confirm: Confirm::default(),
            playlist: None,
        });
        self.show_notice();
    }

    pub(super) fn confirm_do(&mut self, action: Action) {
        let Some(pending) = self.confirm.as_mut() else {
            return;
        };
        match pending.confirm.apply(action) {
            ConfirmEffect::None => {}
            ConfirmEffect::Changed => self.show_notice(),
            ConfirmEffect::Confirmed => self.dialog_answer(true),
            ConfirmEffect::Cancelled => self.dialog_answer(false),
        }
    }

    /// A dialog button was activated: the pending confirmation if there is one, otherwise the
    /// notice dialog.
    pub(super) fn dialog_answer(&mut self, confirmed: bool) {
        let Some(pending) = self.confirm.take() else {
            self.dismiss_notice();
            return;
        };
        if let (ConfirmKind::GuideOffer(_), Some(id)) = (&pending.kind, pending.playlist) {
            self.show_notice();
            self.guide_answer(id, confirmed);
            return;
        }
        if let (true, Some(id)) = (confirmed, pending.playlist) {
            self.show_notice();
            self.delete_playlist(id);
            return;
        }
        if confirmed
            && pending.kind == ConfirmKind::ClearHistory
            && let Some(state) = self.browse.as_mut()
        {
            state.history.clear();
            let playlist = state.playlist;
            if let Err(err) = history::clear_stored(&*self.services.store, playlist) {
                log::warn!("could not clear history: {err}");
            }
            // The video on screen, if any, is not saved again either (FR-025).
            self.forget_progress(playlist);
            self.refresh_personal();
        }
        self.show_notice();
    }
}

fn save_favorites(store: &dyn Store, favorites: &Favorites) {
    if let Err(err) = store.set_favorites(favorites.playlist(), favorites.items()) {
        log::warn!("could not save favorites: {err}");
    }
}
