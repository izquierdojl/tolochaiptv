//! The guide of the playlists (specification 005, US1): when it is downloaded, what the screens
//! show of it and the one offer of the guide a playlist declares.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use slint::ComponentHandle as _;
use tolocha_core::guide::GuideOutcome;
use tolocha_core::guide::schedule::guide_due;
use tolocha_core::guide::{Programme, WINDOW_FUTURE, WINDOW_PAST};
use tolocha_core::library::guide_state;
use tolocha_core::model::{GuideMode, PlaylistId};
use tolocha_core::ports::{CancelToken, Clock, StoreError, StoredPlaylist};
use tolocha_ui::GridBridge;
use tolocha_ui::controllers::browse::GroupRef;
use tolocha_ui::controllers::card::{Card, CardButton, CardEffect};
use tolocha_ui::controllers::confirm::{Confirm, ConfirmKind};
use tolocha_ui::controllers::grid::{ChannelInfo, Folder, Grid, GridEffect};
use tolocha_ui::controllers::guide::{Schedule, ScheduleEffect};
use tolocha_ui::controllers::player::Player;
use tolocha_ui::guide_view::{self, GuideData};
use tolocha_ui::input::Action;
use tolocha_ui::present::{self, PanelProgramme};

use super::{Pending, SystemClock, Ui, View, post, with_ui};
use crate::guide_worker::{GuideReader, Place, Reply, Request};

/// How often what is on screen is looked at (FR-011 allows 30 s).
const TICK: Duration = Duration::from_secs(15);
/// Ticks between redraws of the progress bars, and between looks at what is due.
const REDRAW_TICKS: u32 = 4;
const CHECK_TICKS: u32 = 60;

pub(super) struct Guides {
    reader: GuideReader,
    /// The playlist whose guide the screens hold.
    shown: Option<PlaylistId>,
    pub(super) loading: HashSet<PlaylistId>,
    /// "Update now" was pressed: download it after the playlist, whatever its age.
    pub(super) forced: HashSet<PlaylistId>,
    offered: HashSet<PlaylistId>,
    timer: slint::Timer,
    ticks: u32,
    /// The programmes of a channel, over whatever was on screen.
    pub(super) panel: Option<Panel>,
    /// The programme grid, over whatever was on screen.
    pub(super) grid: Option<GridPanel>,
    /// The data of a programme, over all of it.
    card: Option<(Card, Place)>,
}

pub(super) struct GridPanel {
    playlist: PlaylistId,
    grid: Grid,
    folders: Vec<GroupRef>,
    /// A read is on its way.
    reading: bool,
}

pub(super) struct Panel {
    playlist: PlaylistId,
    channel: u32,
    name: String,
    /// `None` until its programmes are read.
    schedule: Option<Schedule>,
}

impl Guides {
    pub(super) fn new(services: &super::Services) -> Self {
        let reader = GuideReader::new(Arc::clone(&services.guides), |reply| {
            post(move |ui| ui.guide_reply(reply));
        });
        Self {
            reader,
            shown: None,
            loading: HashSet::new(),
            forced: HashSet::new(),
            offered: HashSet::new(),
            timer: slint::Timer::default(),
            ticks: 0,
            panel: None,
            grid: None,
            card: None,
        }
    }
}

fn now_seconds() -> i64 {
    SystemClock.now().as_millis() / 1000
}

fn turned_on(row: &StoredPlaylist) -> bool {
    matches!(row.guide.mode, GuideMode::Auto | GuideMode::Custom)
}

impl Ui {
    /// After the channels are on screen: the guide never delays them (FR-004).
    pub(super) fn start_guide(&mut self) {
        let library = Arc::clone(&self.services.library);
        self.services.workers.run(move || {
            // Playlists from files saved before the guide existed are not read again.
            if let Err(err) = library.read_declared_guides() {
                log::warn!("could not look for declared guides: {err}");
            }
            post(Ui::guide_check);
        });
        self.guides
            .timer
            .start(slint::TimerMode::Repeated, TICK, || with_ui(Ui::guide_tick));
    }

    fn guide_row(&self, id: PlaylistId) -> Option<StoredPlaylist> {
        let rows = self.services.library.playlists().ok()?;
        rows.into_iter().find(|p| p.id == id)
    }

    fn shown_playlist(&self) -> Option<PlaylistId> {
        self.browse.as_ref().map(|s| s.playlist)
    }

    /// Another playlist, or another guide for it: read what is stored.
    pub(super) fn guide_show(&mut self) {
        let Some(id) = self.shown_playlist() else {
            return;
        };
        if self.guides.shown != Some(id) {
            guide_view::replace(None, now_seconds());
            self.guides.shown = Some(id);
        }
        self.guide_read();
    }

    fn guide_read(&mut self) {
        let Some(id) = self.guides.shown else { return };
        if self.guide_row(id).is_some_and(|row| turned_on(&row)) {
            self.guides.reader.ask(Request::Now {
                id,
                at: now_seconds(),
            });
        } else {
            self.guide_apply(id, None, now_seconds());
        }
    }

    fn guide_apply(&mut self, id: PlaylistId, data: Option<GuideData>, at: i64) {
        if self.guides.shown != Some(id) || (data.is_none() && !guide_view::is_shown()) {
            return;
        }
        guide_view::replace(data, at);
        self.guide_redraw();
    }

    fn guide_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Now { id, data, at } => self.guide_apply(id, data, at),
            Reply::Day(programmes) => {
                let Some(panel) = self.guides.panel.as_mut() else {
                    return;
                };
                let offset = guide_view::local_offset;
                panel.schedule = Some(Schedule::new(
                    panel.name.clone(),
                    programmes,
                    now_seconds(),
                    &offset,
                ));
                self.present_guide();
            }
            Reply::Grid { wanted, programmes } => {
                if let Some(open) = self.guides.grid.as_mut() {
                    open.reading = false;
                    open.grid.loaded(&wanted, programmes);
                    self.present_grid();
                }
            }
            Reply::Programme { programme, place } => self.open_card(programme, place),
        }
    }

    /// What asked for the data of a programme is still on screen, with nothing over it.
    fn is_in_front(&self, place: Place) -> bool {
        let (panel, grid) = (self.guides.panel.is_some(), self.guides.grid.is_some());
        match place {
            Place::Schedule => panel,
            Place::Grid { .. } => grid,
            Place::Player(channel) => {
                !panel
                    && !grid
                    && matches!(&self.view, View::Player(s) if s.player.channel() == channel)
            }
        }
    }

    fn open_card(&mut self, programme: Option<Programme>, place: Place) {
        if !self.is_in_front(place) {
            return;
        }
        let button = match place {
            Place::Grid { watch } => watch.map(|_| CardButton::Watch),
            Place::Schedule => None,
            Place::Player(_) => Some(CardButton::Technical),
        };
        match (programme, button) {
            (Some(programme), _) => {
                self.guides.card = Some((Card::new(programme, button), place));
                self.present_card();
            }
            // The guide changed meanwhile: go on without the card.
            (None, Some(button)) => self.card_pressed(button, place),
            (None, None) => {}
        }
    }

    /// The grid, the programmes of a channel or the data of one are over the screen.
    pub(super) fn guide_in_front(&self) -> bool {
        self.card_open() || self.guides.grid.is_some() || self.guides.panel.is_some()
    }

    pub(super) fn card_open(&self) -> bool {
        self.guides.card.is_some()
    }

    fn present_card(&self) {
        if let Some(app) = self.window() {
            let card = self.guides.card.as_ref().map(|(card, _)| card);
            present::card(&app, card, self.settings.language.code());
        }
    }

    pub(super) fn card_do(&mut self, f: impl FnOnce(&mut Card) -> CardEffect) {
        let Some((card, place)) = self.guides.card.as_mut() else {
            return;
        };
        let place = *place;
        match f(card) {
            CardEffect::None => {}
            CardEffect::Changed => self.present_card(),
            CardEffect::Pressed(button) => {
                self.close_card();
                self.card_pressed(button, place);
            }
        }
    }

    fn card_pressed(&mut self, button: CardButton, place: Place) {
        match (button, place) {
            (CardButton::Watch, Place::Grid { watch: Some(index) }) => {
                self.grid_do(|_| GridEffect::Play(index));
            }
            (CardButton::Technical, _) => self.player_do(Player::show_technical),
            _ => {}
        }
    }

    pub(super) fn close_card(&mut self) {
        if self.guides.card.take().is_some() {
            self.present_card();
        }
    }

    /// "Information" on a channel with a guide: what is seen now, also behind live.
    pub(super) fn show_programme(&mut self, behind: i64) {
        let View::Player(state) = &self.view else {
            return;
        };
        let index = state.player.channel();
        let found = state.snapshot.channel(index).and_then(|c| {
            let tvg_id = c.tvg_id.as_deref();
            let channel = guide_view::channel_number(tvg_id, &c.name)?;
            let current = guide_view::panel(tvg_id, &c.name, behind)?.current?;
            Some((channel, current.start))
        });
        let playlist = state.playlist;
        match found {
            Some((channel, start)) => self.guides.reader.ask(Request::Programme {
                id: playlist,
                channel,
                start,
                place: Place::Player(index),
            }),
            None => self.player_do(Player::show_technical),
        }
    }

    fn present_guide(&self) {
        if let Some(app) = self.window() {
            let schedule = self.guides.panel.as_ref().and_then(|p| p.schedule.as_ref());
            present::schedule(&app, schedule, self.settings.language.code());
        }
    }

    /// Whether the channel of the shown playlist at `index` has programmes to list.
    pub(super) fn guide_has(&self, index: u32) -> bool {
        self.browse
            .as_ref()
            .and_then(|s| s.browse.snapshot().channel(index))
            .is_some_and(|c| guide_view::channel_number(c.tvg_id.as_deref(), &c.name).is_some())
    }

    /// The programmes of a channel, from a day ago to a week ahead. Playback goes on.
    pub(super) fn open_schedule(&mut self, index: u32) {
        let Some(state) = self.browse.as_ref() else {
            return;
        };
        let Some(c) = state.browse.snapshot().channel(index) else {
            return;
        };
        let Some(channel) = guide_view::channel_number(c.tvg_id.as_deref(), &c.name) else {
            return;
        };
        let playlist = state.playlist;
        self.guides.panel = Some(Panel {
            playlist,
            channel,
            name: c.name.clone(),
            schedule: None,
        });
        let now = now_seconds();
        self.guides.reader.ask(Request::Day {
            id: playlist,
            channel,
            from: now - WINDOW_PAST,
            to: now + WINDOW_FUTURE,
        });
    }

    pub(super) fn guide_do(&mut self, f: impl FnOnce(&mut Schedule) -> ScheduleEffect) {
        let Some(panel) = self.guides.panel.as_mut() else {
            return;
        };
        let Some(schedule) = panel.schedule.as_mut() else {
            return;
        };
        match f(schedule) {
            ScheduleEffect::None => {}
            ScheduleEffect::Changed => self.present_guide(),
            ScheduleEffect::Detail(start) => self.guides.reader.ask(Request::Programme {
                id: panel.playlist,
                channel: panel.channel,
                start,
                place: Place::Schedule,
            }),
            ScheduleEffect::Close => self.close_guide(),
        }
    }

    /// A key while the guide is open. "Back" closes it even before it is read.
    pub(super) fn guide_key(&mut self, action: Action) {
        let read = self
            .guides
            .panel
            .as_ref()
            .is_some_and(|p| p.schedule.is_some());
        if read {
            self.guide_do(|s| s.apply(action));
        } else if action == Action::Back {
            self.close_guide();
        }
    }

    pub(super) fn close_guide(&mut self) {
        self.guides.panel = None;
        self.present_guide();
    }

    /// The grid of the folder on screen, at the present.
    pub(super) fn open_grid(&mut self) {
        let playing = match &self.view {
            View::Player(state) => Some(state.player.channel()),
            _ => None,
        };
        let Some(state) = self.browse.as_ref() else {
            return;
        };
        if !state.browse.has_guide() {
            return;
        }
        let browse = &state.browse;
        let groups = browse.visible_groups();
        let mut current = browse.group_index().min(groups.len().saturating_sub(1));
        let channels: Vec<Vec<u32>> = groups.iter().map(|&g| browse.channels_of(g)).collect();
        // On the channel being watched, else on the focused one.
        let target = playing.or_else(|| browse.focused_channel());
        let mut row = 0;
        if let Some(target) = target {
            let here = |i: usize| {
                channels
                    .get(i)
                    .and_then(|c| c.iter().position(|&n| n == target))
            };
            if here(current).is_none()
                && let Some(other) = (0..channels.len()).find(|&i| {
                    matches!(groups.get(i), Some(GroupRef::Playlist(_))) && here(i).is_some()
                })
            {
                current = other;
            }
            row = here(current).unwrap_or(0);
        }
        let snapshot = Arc::clone(browse.snapshot());
        let folders: Vec<Folder> = channels
            .into_iter()
            .map(|channels| Folder {
                name: String::new(),
                channels,
            })
            .collect();
        let info = move |index: u32| {
            snapshot.channel(index).map_or_else(
                || ChannelInfo {
                    number: 0,
                    name: String::new(),
                    guide: None,
                },
                |c| ChannelInfo {
                    number: c.number,
                    name: c.name.clone(),
                    guide: guide_view::channel_number(c.tvg_id.as_deref(), &c.name),
                },
            )
        };
        let grid = Grid::new(folders, current, row, now_seconds(), Box::new(info));
        self.guides.grid = Some(GridPanel {
            playlist: state.playlist,
            grid,
            folders: groups.to_vec(),
            reading: false,
        });
        self.grid_read();
        self.present_grid();
    }

    /// Reads the programmes the grid lacks.
    fn grid_read(&mut self) {
        let Some(open) = self.guides.grid.as_mut() else {
            return;
        };
        if open.reading {
            return;
        }
        if let Some(wanted) = open.grid.wanted() {
            open.reading = true;
            self.guides.reader.ask(Request::Grid {
                id: open.playlist,
                wanted,
            });
        }
    }

    fn present_grid(&mut self) {
        // The answer may leave rows that were scrolled to meanwhile.
        self.grid_read();
        let Some(app) = self.window() else { return };
        let Some(state) = self.browse.as_ref() else {
            return;
        };
        let open = self.guides.grid.as_ref().and_then(|open| {
            let folder = *open.folders.get(open.grid.folder_index())?;
            Some((&open.grid, folder))
        });
        present::grid(
            &app,
            open,
            state.browse.snapshot(),
            self.settings.language.code(),
        );
    }

    pub(super) fn grid_do(&mut self, f: impl FnOnce(&mut Grid) -> GridEffect) {
        let Some(open) = self.guides.grid.as_mut() else {
            return;
        };
        match f(&mut open.grid) {
            GridEffect::None => {}
            GridEffect::Changed => self.present_grid(),
            GridEffect::Detail {
                number,
                start,
                watch,
            } => self.guides.reader.ask(Request::Programme {
                id: open.playlist,
                channel: number,
                start,
                place: Place::Grid { watch },
            }),
            GridEffect::Play(index) => {
                self.close_grid();
                match &self.view {
                    View::Player(state) if state.player.channel() == index => {
                        self.present_player();
                    }
                    _ => self.play(index),
                }
            }
            GridEffect::Close => self.close_grid(),
        }
    }

    /// The rows that fit on screen.
    pub(super) fn grid_fitted(&mut self, rows: usize) {
        self.grid_do(|g| {
            if g.row_count() == rows {
                return GridEffect::None;
            }
            g.set_rows(rows);
            GridEffect::Changed
        });
    }

    /// A key while the grid is open.
    pub(super) fn grid_key(&mut self, action: Action) {
        self.grid_do(|g| g.apply(action));
    }

    pub(super) fn close_grid(&mut self) {
        self.guides.grid = None;
        if let Some(app) = self.window() {
            app.global::<GridBridge>().set_open(false);
        }
    }

    fn guide_redraw(&mut self) {
        let has = guide_view::is_shown();
        let window = self.window();
        if let Some(state) = self.browse.as_mut() {
            state.models.channels.guide_changed();
            if state.browse.has_guide() != has {
                state.browse.set_guide(has);
                if let Some(app) = &window {
                    present::browse(app, &state.browse, &state.name);
                }
            }
        }
        if let Some(open) = self.guides.grid.as_mut() {
            open.grid.set_now(now_seconds());
            self.present_grid();
        }
        if let Some(results) = &self.results {
            results.guide_changed();
        }
        self.present_player();
    }

    /// Downloads the guide of the playlist on screen if it is due, and offers a declared one.
    pub(super) fn guide_check(&mut self) {
        let Some(id) = self.shown_playlist() else {
            return;
        };
        let Some(row) = self.guide_row(id) else {
            return;
        };
        if guide_due(&guide_state(&row.guide), SystemClock.now()) {
            self.guide_load(id);
        }
        self.guide_offer();
    }

    /// "Update now": the guide too, if it is turned on (FR-003).
    pub(super) fn guide_refresh_now(&mut self, id: PlaylistId) {
        if self.guide_row(id).is_some_and(|row| turned_on(&row)) {
            self.guide_load(id);
        }
    }

    /// On a thread of its own: a big guide takes long and must not hold the workers.
    fn guide_load(&mut self, id: PlaylistId) {
        if !self.guides.loading.insert(id) {
            return;
        }
        self.update_playlists();
        let library = Arc::clone(&self.services.library);
        let guides = Arc::clone(&self.services.guides);
        let language = self.settings.language.code();
        let spawned = std::thread::Builder::new()
            .name("tolocha-guide-load".into())
            .spawn(move || {
                let result = library.load_guide(id, &*guides, language, &CancelToken::new());
                post(move |ui| ui.guide_loaded(id, result));
            });
        if let Err(err) = spawned {
            log::error!("could not start the guide download: {err}");
            self.guides.loading.remove(&id);
        }
    }

    fn guide_loaded(&mut self, id: PlaylistId, result: Result<Option<GuideOutcome>, StoreError>) {
        self.guides.loading.remove(&id);
        match result {
            // Never the address: errors do not carry it.
            Ok(Some(GuideOutcome::Ok(summary))) => log::info!(
                "guide of playlist {} loaded: {} channels, {} programmes, {} discarded{}",
                id.0,
                summary.channels,
                summary.programmes,
                summary.discarded,
                if summary.truncated { ", cut" } else { "" }
            ),
            Ok(Some(GuideOutcome::Failed(err))) => {
                log::warn!("guide of playlist {} failed: {err}", id.0);
            }
            Ok(None) => {}
            Err(err) => log::warn!("could not record the guide: {err}"),
        }
        self.update_playlists();
        if self.guides.shown == Some(id) {
            self.guide_read();
        }
    }

    /// Once per playlist, over the channel list and never over a video or another question.
    pub(super) fn guide_offer(&mut self) {
        if !matches!(self.view, View::Browse) || self.confirm.is_some() {
            return;
        }
        let Some(row) = self.shown_playlist().and_then(|id| self.guide_row(id)) else {
            return;
        };
        if !row.guide.should_offer() || !self.guides.offered.insert(row.id) {
            return;
        }
        self.confirm = Some(Pending {
            kind: ConfirmKind::GuideOffer(row.name.as_str().to_owned()),
            confirm: Confirm::default(),
            playlist: Some(row.id),
        });
        self.show_notice();
    }

    pub(super) fn guide_answer(&mut self, id: PlaylistId, accept: bool) {
        if let Err(err) = self.services.library.answer_guide_offer(id, accept) {
            log::warn!("could not save the choice of guide: {err}");
        }
        if accept {
            self.guide_show();
            self.guide_check();
        }
    }

    /// The guide was turned on, off or changed.
    pub(super) fn guide_changed(&mut self, id: PlaylistId) {
        if self.guides.shown == Some(id) {
            self.guide_read();
        }
        self.guide_check();
    }

    fn guide_tick(&mut self) {
        self.guides.ticks = self.guides.ticks.wrapping_add(1);
        let now = now_seconds();
        if guide_view::is_shown() {
            guide_view::set_time(now);
            if guide_view::outdated(now) {
                self.guide_read();
            } else if self.guides.ticks.is_multiple_of(REDRAW_TICKS) {
                self.guide_redraw();
            }
        }
        if self.guides.ticks.is_multiple_of(CHECK_TICKS) {
            self.guide_check();
        } else {
            self.guide_offer();
        }
    }

    /// What the player panel says of the channel on screen, `behind` seconds behind live.
    pub(super) fn guide_panel(
        &self,
        tvg_id: Option<&str>,
        name: &str,
        behind: i64,
    ) -> PanelProgramme {
        let Some(panel) = guide_view::panel(tvg_id, name, behind) else {
            return PanelProgramme::default();
        };
        let language = self.settings.language.code();
        let clock = |at| guide_view::local_clock(at, language);
        PanelProgramme {
            now: panel
                .current
                .map(|p| format!("{} – {}  {}", clock(p.start), clock(p.stop), p.title))
                .unwrap_or_default(),
            percent: panel.percent,
            next: panel
                .next
                .map(|p| format!("{}  {}", clock(p.start), p.title))
                .unwrap_or_default(),
        }
    }
}
