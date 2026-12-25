//! Where the films and episodes of the shown playlist were left (specification 004; R-50):
//! read on a worker thread, kept in memory and written without waiting.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use tolocha_core::identity::ChannelKey;
use tolocha_core::model::PlaylistId;
use tolocha_core::progress::{Progress, ProgressState, ProgressUpdate};
use tolocha_core::redact::SecretUrl;
use tolocha_core::video::{Media, looks_like_video};
use tolocha_ui::controllers::browse::Target;
use tolocha_ui::controllers::context_menu::VideoItems;
use tolocha_ui::models::marks::{self, Mark};

use super::{Ui, View, post};

/// What closing waits for the writes, at most.
const FLUSH_LIMIT: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct ProgressCache {
    /// The playlist whose progress is here or on its way.
    playlist: Option<PlaylistId>,
    entries: HashMap<ChannelKey, Progress>,
    loaded: bool,
    /// An entry to open as soon as the progress arrives.
    waiting: Option<u32>,
    /// The playlist of what is being played.
    playing: Option<PlaylistId>,
    /// The next entry opened starts from the beginning.
    from_start: bool,
    /// What the entries played since the app was opened turned out to be (FR-030).
    videos: HashSet<ChannelKey>,
    live: HashSet<ChannelKey>,
}

fn mark_of(progress: &Progress) -> Option<Mark> {
    match progress.state {
        ProgressState::Watched => Some(Mark::Watched),
        ProgressState::Partial => progress.percent().map(Mark::Partial),
    }
}

impl ProgressCache {
    /// What the context menu offers about a row; `url` is missing if the entry is gone. Nothing
    /// is connected to find out (FR-002, FR-030).
    pub(super) fn items(&self, key: &ChannelKey, url: Option<&SecretUrl>) -> VideoItems {
        let state = self.entries.get(key).map(|p| p.state);
        let video = match url {
            Some(url) => self.is_video(key, url),
            None => state.is_some() || self.videos.contains(key),
        };
        VideoItems {
            resumable: state == Some(ProgressState::Partial),
            can_mark_watched: video && state != Some(ProgressState::Watched),
            can_mark_unwatched: state.is_some(),
        }
    }

    /// Known without connecting: it has progress, it played as a video, or it looks like one.
    pub(super) fn is_video(&self, key: &ChannelKey, url: &SecretUrl) -> bool {
        self.entries.contains_key(key)
            || self.videos.contains(key)
            || (!self.live.contains(key) && looks_like_video(url))
    }

    /// The next entry opened starts from the beginning.
    pub(super) fn start_over(&mut self) {
        self.from_start = true;
    }

    /// The engine found out what an entry is.
    pub(super) fn found(&mut self, key: &ChannelKey, media: Media) {
        let (is, is_not) = match media {
            Media::Video { .. } => (&mut self.videos, &mut self.live),
            Media::Live => (&mut self.live, &mut self.videos),
        };
        is_not.remove(key);
        is.insert(key.clone());
    }

    /// What to open an entry with, once.
    pub(super) fn open(&mut self, key: &ChannelKey) -> Option<Progress> {
        if std::mem::take(&mut self.from_start) {
            return None;
        }
        self.entries.get(key).cloned()
    }

    /// `true` if `channel` of `playlist` has to wait to be opened; it is remembered.
    pub(super) fn wait_for(&mut self, playlist: PlaylistId, channel: u32) -> bool {
        let wait = self.playlist == Some(playlist) && !self.loaded;
        self.waiting = wait.then_some(channel);
        wait
    }

    pub(super) fn playing(&mut self, playlist: PlaylistId) {
        self.playing = Some(playlist);
    }

    /// The history of `playlist` was cleared. `true` if it is the one shown.
    fn clear(&mut self, playlist: PlaylistId) -> bool {
        let shown = self.playlist == Some(playlist);
        if shown {
            self.entries.clear();
            marks::replace([]);
        }
        shown
    }
}

impl Ui {
    /// Reads the progress of the playlist now shown, unless it is already here.
    pub(super) fn load_progress(&mut self, playlist: PlaylistId) {
        if self.progress.playlist == Some(playlist) {
            return;
        }
        self.progress.playlist = Some(playlist);
        self.progress.entries.clear();
        marks::replace([]);
        self.progress.loaded = false;
        self.progress.waiting = None;
        let store = self.services.store.clone();
        self.services.workers.run(move || {
            let rows = store.progress(playlist).unwrap_or_else(|err| {
                log::warn!("could not read the video progress: {err}");
                Vec::new()
            });
            post(move |ui| ui.progress_loaded(playlist, rows));
        });
    }

    /// Positions arrived from another device: read again, keeping what is shown meanwhile.
    pub(super) fn reload_progress(&mut self, playlist: PlaylistId) {
        if self.progress.playlist != Some(playlist) {
            return;
        }
        // A video opened now waits for them.
        self.progress.loaded = false;
        let store = self.services.store.clone();
        self.services
            .workers
            .run(move || match store.progress(playlist) {
                Ok(rows) => post(move |ui| ui.progress_loaded(playlist, rows)),
                Err(err) => {
                    log::warn!("could not read the video progress: {err}");
                    post(move |ui| ui.progress_ready(playlist));
                }
            });
    }

    fn progress_loaded(&mut self, playlist: PlaylistId, rows: Vec<Progress>) {
        if self.progress.playlist != Some(playlist) {
            return;
        }
        marks::replace(
            rows.iter()
                .filter_map(|p| mark_of(p).map(|m| (p.key.clone(), m))),
        );
        self.progress.entries = rows.into_iter().map(|p| (p.key.clone(), p)).collect();
        self.redraw_rows();
        self.progress_ready(playlist);
    }

    /// Opens the video that was waiting for its position.
    fn progress_ready(&mut self, playlist: PlaylistId) {
        if self.progress.playlist != Some(playlist) {
            return;
        }
        self.progress.loaded = true;
        if let Some(channel) = self.progress.waiting.take()
            && matches!(&self.view, View::Player(s) if s.player.channel() == channel)
        {
            self.start_channel(channel);
        }
    }

    /// Stores what the session asks to, without waiting.
    pub(super) fn drain_progress(&mut self) {
        let updates = self.playback.session.take_progress();
        let Some(playlist) = self.progress.playing else {
            return;
        };
        for update in updates {
            self.store_progress(playlist, update);
        }
    }

    /// Writes one change without waiting and shows it in the lists.
    fn store_progress(&mut self, playlist: PlaylistId, update: ProgressUpdate) {
        let written = match &update {
            ProgressUpdate::Save(progress) => self.services.store.save_progress(playlist, progress),
            ProgressUpdate::Delete(key) => self.services.store.delete_progress(playlist, key),
        };
        if let Err(err) = written {
            log::warn!("could not save the video progress: {err}");
        }
        if self.progress.playlist != Some(playlist) {
            return;
        }
        let (key, mark) = match update {
            ProgressUpdate::Save(progress) => {
                let change = (progress.key.clone(), mark_of(&progress));
                self.progress.entries.insert(progress.key.clone(), progress);
                change
            }
            ProgressUpdate::Delete(key) => {
                self.progress.entries.remove(&key);
                (key, None)
            }
        };
        marks::set(key.clone(), mark);
        if let Some(state) = &self.browse {
            state.models.channels.mark_changed(&key);
        }
        if let Some(results) = &self.results {
            results.mark_changed(&key);
        }
    }

    fn redraw_rows(&mut self) {
        if let Some(state) = self.browse.as_mut() {
            state.models.group_changed(&state.browse);
        }
    }

    /// What the menu of `target` offers about its film or episode.
    pub(super) fn video_items(&self, target: &Target) -> VideoItems {
        let url = target.channel.and_then(|i| {
            let snapshot = self.browse.as_ref()?.browse.snapshot();
            snapshot.channel(i).map(|c| &c.url)
        });
        self.progress.items(&target.key, url)
    }

    /// «Marcar como visto» and «Marcar como no visto» (FR-022, FR-029).
    pub(super) fn mark_video(&mut self, target: &Target, watched: bool) {
        let Some(playlist) = self.browse.as_ref().map(|s| s.playlist) else {
            return;
        };
        self.drain_progress();
        // Nothing more is saved of the video on screen in this playback (rule 5).
        if matches!(&self.view, View::Player(s) if Some(s.player.channel()) == target.channel) {
            self.playback.session.stop_tracking();
        }
        let update = if watched {
            ProgressUpdate::Save(Progress {
                key: target.key.clone(),
                position_ms: 0,
                duration_ms: self
                    .progress
                    .entries
                    .get(&target.key)
                    .and_then(|p| p.duration_ms),
                state: ProgressState::Watched,
            })
        } else {
            ProgressUpdate::Delete(target.key.clone())
        };
        self.store_progress(playlist, update);
    }

    /// «Borrar historial» also forgets where the videos were left (FR-025).
    pub(super) fn forget_progress(&mut self, playlist: PlaylistId) {
        self.playback.session.stop_tracking();
        if self.progress.clear(playlist) {
            self.redraw_rows();
        }
    }

    /// «Ver desde el principio» (FR-017): what was saved stays until something new is.
    pub(super) fn play_from_start(&mut self, channel: u32) {
        self.progress.start_over();
        self.play(channel);
    }

    /// Saves where the video is: the app goes to the background or closes.
    pub(super) fn save_progress_now(&mut self) {
        self.playback.session.save_now();
        self.drain_progress();
    }

    /// Once the event loop has ended: the last position, on disk.
    pub(super) fn shutdown_progress(&mut self) {
        self.save_progress_now();
        if !self.services.store.flush(FLUSH_LIMIT) {
            log::warn!("the video progress was not written in time");
        }
    }
}
