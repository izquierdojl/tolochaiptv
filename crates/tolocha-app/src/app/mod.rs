//! Wiring of the services, the controllers and the window (T036, T062).
//!
//! Controller state lives on the UI thread in [`Ui`]; workers report back through
//! `slint::invoke_from_event_loop`, which runs the result on the UI thread.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use crate::diagnostics::ZapBench;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use slint::ComponentHandle;
use tolocha_core::favorites::Favorites;
use tolocha_core::history::History;
use tolocha_core::library::{AddError, Added, Library, LoadProgress};
use tolocha_core::model::{LoadError, PlaylistId, Settings, Timestamp};
use tolocha_core::ports::{
    CancelToken, Clock, Fetcher, GuideStore, Links, LogoCache, Store, StoredPlaylist,
    UpdateInstaller,
};
use tolocha_core::refresh::RefreshScheduler;
use tolocha_core::search::SearchIndex;
use tolocha_core::snapshot::PlaylistSnapshot;
use tolocha_store::backup::{Backups, Opened};
use tolocha_store::changes::SqliteChanges;
use tolocha_sync::Sharing;
use tolocha_ui::controllers::about::About;
use tolocha_ui::controllers::backup::BackupView;
use tolocha_ui::controllers::browse::{Browse, BrowseEffect, Column, GroupRef, Target, TopBarItem};
use tolocha_ui::controllers::confirm::{Confirm, ConfirmKind};
use tolocha_ui::controllers::context_menu::{ContextMenu, MenuEffect};
use tolocha_ui::controllers::grid::{Grid, GridEffect};
use tolocha_ui::controllers::guide::Schedule;
use tolocha_ui::controllers::long_press::{HOLD, LongPress};
use tolocha_ui::controllers::notifications::{Notice, Notifications, after_load};
use tolocha_ui::controllers::playlist_form::{
    Field, FormEffect, GuideKind, PlaylistForm, SourceKind,
};
use tolocha_ui::controllers::playlists::PlaylistsView;
use tolocha_ui::controllers::search::{SearchEffect, SearchFocus, SearchView};
use tolocha_ui::controllers::settings::SettingsView;
use tolocha_ui::controllers::sharing::{SharingView, Then};
use tolocha_ui::file_picker::{FilePicker, PickedBackup};
use tolocha_ui::form_factor::{self, FormFactor};
use tolocha_ui::input::{Action, Direction, InputContext, Key, KeyPress, map_key};
use tolocha_ui::models::ResultsModel;
use tolocha_ui::present::{self, BrowseModels};
use tolocha_ui::{
    AppState, AppWindow, BrowseBridge, CardBridge, FormBridge, FormField, GridBridge, GuideBridge,
    GuideChoiceKind, MenuBridge, PlaylistsBridge, PointerBridge, Screen, SearchBridge,
    SettingsBridge, Theme, WelcomeBridge,
};

use crate::logos::{LogoHeaders, LogoLoader};
use crate::search_worker::{SearchRequest, SearchWorker};

mod about;
mod backup;
mod guide;
mod manage;
mod personal;
mod player;
mod progress;
pub(crate) mod sharing;
use crate::workers::Workers;
pub use player::Engine;

/// Report progress to the UI at most every this many bytes.
const PROGRESS_STEP: u64 = 256 * 1024;

/// Wall clock and monotonic time of the running system.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
            .unwrap_or(0);
        Timestamp::from_millis(millis)
    }

    fn monotonic(&self) -> Instant {
        Instant::now()
    }
}

/// Services shared with the workers.
#[derive(Clone)]
pub struct Services {
    pub store: Arc<dyn Store>,
    pub library: Arc<Library>,
    pub picker: Arc<dyn FilePicker>,
    pub backups: Backups,
    pub sharing: Sharing,
    pub changes: SqliteChanges,
    pub workers: Workers,
    pub search: Arc<SearchWorker>,
    pub logo_cache: Arc<dyn LogoCache>,
    /// Asks for the latest release.
    pub releases: Arc<dyn Fetcher>,
    /// Downloads the package of a new version.
    pub packages: Arc<dyn Fetcher>,
    pub installer: Arc<dyn UpdateInstaller>,
    pub links: Arc<dyn Links>,
    /// The cache directory of the app.
    pub cache: PathBuf,
    /// The programme guides stored on this device.
    pub guides: Arc<dyn GuideStore>,
}

impl std::fmt::Debug for Services {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Services").finish_non_exhaustive()
    }
}

/// Options that change how the window starts.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Debug builds only: save a picture of the window to this file and quit.
    pub snapshot: Option<PathBuf>,
    /// Debug builds only: open the add-playlist form at start-up.
    pub open_form: bool,
    /// Debug builds only: open the search with this query at start-up.
    pub search: Option<String>,
    /// Debug builds only: open "playlists", "settings", "about" or "schedule" at start-up.
    pub screen: Option<String>,
    /// Debug builds only: play the channel with this number at start-up.
    pub play: Option<u32>,
    /// Measure 20 channel changes from this channel number, print them and quit.
    pub bench_zap: Option<u32>,
    /// Measure the start-up until the list is visible, print it and quit.
    pub bench_startup: bool,
    /// Show the frames drawn per second.
    pub fps: bool,
    /// Log the memory of the process every few seconds.
    pub mem: bool,
    /// The `video-sync` mode in use, named in the timing lines of `--fps`.
    pub video_sync: String,
}

enum View {
    Loading,
    Welcome,
    Form {
        form: Box<PlaylistForm>,
        cancel: Option<CancelToken>,
        /// Opened from the playlist manager: go back there when it closes.
        back_to_playlists: bool,
    },
    Browse,
    Search(SearchView),
    Playlists(PlaylistsView),
    Settings(SettingsView),
    About,
    Backup(BackupView),
    Sharing(SharingView),
    Player(Box<player::PlayerState>),
}

/// A two-button confirmation waiting for an answer.
struct Pending {
    kind: ConfirmKind,
    confirm: Confirm,
    playlist: Option<PlaylistId>,
}

struct BrowseState {
    browse: Browse,
    models: BrowseModels,
    playlist: PlaylistId,
    name: String,
    /// Built on a worker after the snapshot is shown, or on first search if not ready.
    index: Option<Arc<SearchIndex>>,
    favorites: Favorites,
    history: History,
}

struct Ui {
    app: slint::Weak<AppWindow>,
    services: Services,
    settings: Settings,
    view: View,
    browse: Option<BrowseState>,
    notifications: Notifications,
    form_factor: FormFactor,
    results: Option<Rc<ResultsModel>>,
    menu: Option<ContextMenu>,
    confirm: Option<Pending>,
    scheduler: RefreshScheduler,
    /// Playlists being refreshed in the background.
    refreshing: std::collections::HashSet<PlaylistId>,
    playback: player::Playback,
    logos: LogoLoader,
    /// "OK" held on a list row (contracts/input-actions.md).
    long_press: LongPress,
    hold_timer: slint::Timer,
    /// `--bench-zap` in progress.
    bench: Option<ZapBench>,
    bench_timer: slint::Timer,
    fps_timer: slint::Timer,
    sync_timer: slint::Timer,
    mem_timer: slint::Timer,
    progress: progress::ProgressCache,
    /// Kept while the app runs: a download goes on when the page is left.
    about: About,
    /// The file chosen to import, and what it holds once opened.
    picked_backup: Option<Arc<PickedBackup>>,
    opened_backup: Option<Opened>,
    /// The second button of the first screen has the focus.
    welcome_focus: usize,
    sharing_state: sharing::SharingState,
    update_cancel: CancelToken,
    guides: guide::Guides,
}

thread_local! {
    static UI: RefCell<Option<Rc<RefCell<Ui>>>> = const { RefCell::new(None) };
}

/// Runs `f` on the UI state. Must be called on the UI thread.
fn with_ui(f: impl FnOnce(&mut Ui)) {
    let ui = UI.with(|cell| cell.borrow().clone());
    let Some(ui) = ui else {
        return;
    };
    match ui.try_borrow_mut() {
        Ok(mut ui) => f(&mut ui),
        Err(_) => log::error!("re-entrant access to the UI state ignored"),
    }
}

/// Runs `f` on the UI thread with the UI state.
fn post(f: impl FnOnce(&mut Ui) + Send + 'static) {
    if let Err(err) = slint::invoke_from_event_loop(move || with_ui(f)) {
        log::error!("event loop is gone: {err}");
    }
}

/// Lists ask for the logos of their rows; downloads run on their own threads.
fn start_logos(services: &Services) -> LogoLoader {
    let loader = LogoLoader::start(
        Arc::clone(&services.logo_cache),
        Arc::new(tolocha_net::UreqFetcher::for_logos()),
        tolocha_store::logos::MAX_LOGO_BYTES,
        |url, file| {
            post(move |ui| {
                if tolocha_ui::logos::deliver(&url, file.as_deref()) {
                    ui.logo_arrived(&url);
                }
            });
        },
    );
    let queue = loader.clone();
    tolocha_ui::logos::set_requester(move |url| {
        if let Some(dropped) = queue.request(url) {
            tolocha_ui::logos::abandon(&dropped);
        }
    });
    loader
}

pub fn run(
    services: Services,
    settings: Settings,
    options: Options,
    engine: Option<Engine>,
) -> Result<(), String> {
    let app = AppWindow::new().map_err(|e| e.to_string())?;
    // Matches the .desktop file, so the desktop shows its name and icon for the window.
    if let Err(err) = slint::set_xdg_app_id("io.github.izquierdojl.TolochaIPTV") {
        log::warn!("could not set the application id: {err}");
    }
    #[cfg(target_os = "android")]
    crate::platform::android::set_key_sink({
        let app = app.as_weak();
        move |event| {
            let _ = app.upgrade_in_event_loop(move |app| app.window().dispatch_event(event));
        }
    });
    // Queued for the UI thread like the keys, without waiting on the one of Java.
    #[cfg(target_os = "android")]
    crate::platform::android::set_background_sink({
        let app = app.as_weak();
        move || {
            let _ = app.upgrade_in_event_loop(|_| with_ui(Ui::background));
        }
    });
    #[cfg(target_os = "android")]
    crate::platform::android::set_foreground_sink({
        let app = app.as_weak();
        move || {
            let _ = app.upgrade_in_event_loop(|_| with_ui(Ui::foreground));
        }
    });
    let playback = player::Playback::new(&app, engine);
    if let Err(err) = slint::select_bundled_translation(settings.language.code()) {
        log::warn!("translation not selected: {err:?}");
    }

    let logos = start_logos(&services);
    let about = About::new(
        Arc::clone(&services.installer),
        about::package_path(&services.cache),
        settings.update_checked_at,
    );
    let ui = Rc::new(RefCell::new(Ui {
        app: app.as_weak(),
        about,
        picked_backup: None,
        opened_backup: None,
        welcome_focus: 0,
        sharing_state: sharing::SharingState::default(),
        update_cancel: CancelToken::new(),
        guides: guide::Guides::new(&services),
        services,
        settings,
        view: View::Loading,
        browse: None,
        notifications: Notifications::default(),
        form_factor: FormFactor::Desktop,
        results: None,
        menu: None,
        confirm: None,
        scheduler: RefreshScheduler::new(Arc::new(SystemClock)),
        refreshing: std::collections::HashSet::new(),
        playback,
        logos,
        long_press: LongPress::default(),
        hold_timer: slint::Timer::default(),
        bench: None,
        bench_timer: slint::Timer::default(),
        fps_timer: slint::Timer::default(),
        sync_timer: slint::Timer::default(),
        mem_timer: slint::Timer::default(),
        progress: progress::ProgressCache::default(),
    }));
    UI.with(|cell| *cell.borrow_mut() = Some(Rc::clone(&ui)));

    connect(&app);
    player::connect(&app);
    about::connect(&app);
    backup::connect(&app);
    sharing::connect(&app);
    tolocha_ui::pointer::connect(&app);
    with_ui(Ui::start);
    with_ui(Ui::check_refreshes);
    // After the channels are shown.
    with_ui(Ui::start_updates);
    with_ui(Ui::start_guide);
    with_ui(Ui::start_sharing);
    match options.screen.as_deref() {
        Some("playlists") => with_ui(Ui::open_playlists),
        Some("settings") => with_ui(Ui::open_settings),
        Some("about") => with_ui(Ui::open_about),
        Some("backup") => with_ui(Ui::open_backup),
        Some("sharing") => with_ui(Ui::open_sharing),
        // Once the guide has been read.
        Some("grid") => slint::Timer::single_shot(std::time::Duration::from_millis(900), || {
            with_ui(Ui::open_grid);
        }),
        Some("schedule") => {
            slint::Timer::single_shot(std::time::Duration::from_millis(700), || {
                with_ui(|ui| ui.open_schedule(0));
            })
        }
        _ => {}
    }
    if let Some(number) = options.play {
        with_ui(|ui| {
            let channel = ui.browse.as_ref().and_then(|s| s.browse.by_number(number));
            match channel {
                Some(channel) => {
                    ui.browse_select(|b| b.reveal(channel));
                    ui.play(channel);
                }
                None => log::warn!("--play: no channel {number}"),
            }
        });
    }
    if options.fps {
        with_ui(|ui| ui.show_fps(&options.video_sync));
    }
    if options.mem {
        with_ui(Ui::watch_memory);
    }
    let mut bench_error = None;
    if let Some(number) = options.bench_zap {
        with_ui(|ui| {
            if !ui.playback.available() {
                bench_error = Some("--bench-zap: playback is not available".to_owned());
                return;
            }
            let Some(channel) = ui.browse.as_ref().and_then(|s| s.browse.by_number(number)) else {
                bench_error = Some(format!("--bench-zap: no channel {number}"));
                return;
            };
            ui.browse_select(|b| b.reveal(channel));
            ui.start_bench();
            ui.play(channel);
        });
    }
    if let Some(error) = bench_error {
        UI.with(|cell| cell.borrow_mut().take());
        return Err(error);
    }
    if options.bench_startup {
        let mut outcome = Ok(());
        with_ui(|ui| outcome = ui.bench_startup());
        if let Err(error) = outcome {
            UI.with(|cell| cell.borrow_mut().take());
            return Err(error.to_owned());
        }
    }
    if options.open_form {
        with_ui(Ui::open_form);
    }
    if let Some(query) = options.search {
        with_ui(|ui| {
            ui.open_search();
            if let Some(app) = ui.window() {
                app.global::<SearchBridge>()
                    .set_query(query.as_str().into());
            }
            ui.search_do(|s| s.set_query(query));
        });
    }

    if let Some(path) = options.snapshot {
        schedule_snapshot(&app, path);
    }
    let result = app.run().map_err(|e| e.to_string());
    with_ui(Ui::shutdown_progress);
    with_ui(Ui::shutdown_sharing);
    UI.with(|cell| cell.borrow_mut().take());
    result
}

fn connect(app: &AppWindow) {
    app.on_key(|text, shift, ctrl, repeat| {
        let mut handled = false;
        with_ui(|ui| handled = ui.on_key(&text, shift, ctrl, repeat));
        handled
    });
    app.on_key_released(|text| with_ui(|ui| ui.on_key_released(&text)));
    app.global::<PointerBridge>().on_back(|| {
        with_ui(|ui| {
            ui.dispatch(KeyPress::plain(Key::Back));
        });
    });
    app.on_resized(|width| with_ui(|ui| ui.on_resized(width)));

    let state = app.global::<AppState>();
    state.on_dialog_confirmed(|| with_ui(|ui| ui.dialog_answer(true)));
    state.on_dialog_cancelled(|| with_ui(|ui| ui.dialog_answer(false)));

    let menu = app.global::<MenuBridge>();
    menu.on_chosen(|i| with_ui(|ui| ui.menu_do(|m| m.choose(usize::try_from(i).unwrap_or(0)))));
    menu.on_dismissed(|| with_ui(|ui| ui.menu_do(|_| MenuEffect::Close)));

    app.global::<WelcomeBridge>()
        .on_add_playlist(|| with_ui(Ui::open_form));
    app.global::<WelcomeBridge>()
        .on_import_backup(|| with_ui(Ui::import_from_welcome));
    app.global::<WelcomeBridge>()
        .on_join_devices(|| with_ui(Ui::join_from_welcome));

    let form = app.global::<FormBridge>();
    form.on_url_edited(|text| with_ui(|ui| ui.edit_form(|f| f.set_url(text.as_str()))));
    form.on_name_edited(|text| with_ui(|ui| ui.edit_form(|f| f.set_name(text.as_str()))));
    form.on_user_agent_edited(|text| {
        with_ui(|ui| ui.edit_form(|f| f.set_user_agent(text.as_str())));
    });
    form.on_referrer_edited(|text| {
        with_ui(|ui| ui.edit_form(|f| f.set_referrer(text.as_str())));
    });
    form.on_guide_url_edited(|text| {
        with_ui(|ui| ui.edit_form(|f| f.set_guide_url(text.as_str())));
    });
    form.on_set_guide(|choice| {
        with_ui(|ui| {
            ui.edit_form(|f| {
                f.set_guide(match choice {
                    GuideChoiceKind::Declared => GuideKind::Declared,
                    GuideChoiceKind::Custom => GuideKind::Custom,
                    GuideChoiceKind::Off => GuideKind::Off,
                });
                f.focus(Field::Guide);
            });
        });
    });
    form.on_set_file_mode(|file| {
        with_ui(|ui| {
            ui.edit_form(|f| {
                f.set_kind(if file {
                    SourceKind::File
                } else {
                    SourceKind::Url
                });
                f.focus(Field::Kind);
            });
        });
    });
    form.on_field_clicked(|field| with_ui(|ui| ui.edit_form(|f| f.focus(field_from(field)))));
    form.on_pick_file(|| with_ui(|ui| ui.form_effect(FormEffect::PickFile)));
    form.on_save(|| with_ui(|ui| ui.form_effect(FormEffect::Submit)));
    form.on_cancel(|| with_ui(|ui| ui.form_effect(FormEffect::Close)));
    form.on_cancel_load(|| with_ui(|ui| ui.form_effect(FormEffect::CancelLoad)));
    let weak = app.as_weak();
    form.on_release_focus(move || {
        if let Some(app) = weak.upgrade() {
            app.invoke_release_focus();
        }
    });

    let browse = app.global::<BrowseBridge>();
    browse.on_group_clicked(|i| {
        with_ui(|ui| ui.browse_select(|b| b.select_group(usize::try_from(i).unwrap_or(0))));
    });
    browse.on_channel_clicked(|i| {
        with_ui(|ui| ui.browse_select(|b| b.select_channel(usize::try_from(i).unwrap_or(0))));
    });
    browse.on_playlists(|| with_ui(Ui::open_playlists));
    browse.on_settings(|| with_ui(Ui::open_settings));
    browse.on_search(|| with_ui(Ui::open_search));
    browse.on_star_clicked(|i| {
        with_ui(|ui| {
            ui.browse_select(|b| match b.row_target(usize::try_from(i).unwrap_or(0)) {
                Some(t) => BrowseEffect::ToggleFavorite {
                    key: t.key,
                    name: t.name,
                },
                None => BrowseEffect::None,
            });
        });
    });
    browse.on_channel_menu(|i| {
        with_ui(|ui| ui.browse_select(|b| b.context_menu_at(usize::try_from(i).unwrap_or(0))));
    });
    browse.on_channel_dropped(|i, rows| {
        with_ui(|ui| ui.browse_select(|b| b.drag_favorite(usize::try_from(i).unwrap_or(0), rows)));
    });
    browse.on_resume_clicked(|| with_ui(|ui| ui.browse_select(Browse::activate_resume)));
    browse.on_move_done(|confirm| {
        with_ui(|ui| {
            ui.browse_select(|b| {
                b.apply(if confirm {
                    Action::Activate
                } else {
                    Action::Back
                })
            });
        });
    });
    browse.on_clear_history(|| with_ui(Ui::ask_clear_history));

    let lists = app.global::<PlaylistsBridge>();
    lists.on_add(|| with_ui(|ui| ui.playlists_do(PlaylistsView::select_add)));
    lists.on_row_clicked(|i| {
        with_ui(|ui| ui.playlists_do(|v| v.select_row(usize::try_from(i).unwrap_or(0))));
    });
    lists.on_action_clicked(|i, a| {
        with_ui(|ui| {
            ui.playlists_do(|v| {
                v.select_action(
                    usize::try_from(i).unwrap_or(0),
                    usize::try_from(a).unwrap_or(0),
                )
            });
        });
    });
    lists.on_close(|| with_ui(|ui| ui.playlists_do(|v| v.apply(Action::Back))));

    let settings = app.global::<SettingsBridge>();
    settings.on_set_language(|english| {
        with_ui(|ui| {
            ui.settings_do(|v| {
                v.set_language(if english {
                    tolocha_core::model::Language::En
                } else {
                    tolocha_core::model::Language::Es
                })
            });
        });
    });
    settings.on_set_startup(|last| {
        with_ui(|ui| {
            ui.settings_do(|v| {
                v.set_startup(if last {
                    tolocha_core::model::StartupChannel::LastWatched
                } else {
                    tolocha_core::model::StartupChannel::None
                })
            });
        });
    });
    settings.on_group_toggled(|i| {
        with_ui(|ui| ui.settings_do(|v| v.toggle_group(usize::try_from(i).unwrap_or(0))));
    });
    settings.on_set_update_check(|on| {
        with_ui(|ui| ui.settings_do(|v| v.set_update_check(on)));
    });
    settings.on_set_guide(|on| with_ui(|ui| ui.settings_do(|v| v.set_guide(on))));
    settings.on_open_about(|| with_ui(|ui| ui.settings_do(SettingsView::open_about)));
    settings.on_close(|| with_ui(|ui| ui.settings_do(|v| v.apply(Action::Back))));

    let guide = app.global::<GuideBridge>();
    guide.on_row_clicked(|row| {
        if let Ok(row) = usize::try_from(row) {
            with_ui(|ui| ui.guide_do(|s| s.choose(row)));
        }
    });
    guide.on_previous_day(|| with_ui(|ui| ui.guide_do(Schedule::previous_day)));
    guide.on_next_day(|| with_ui(|ui| ui.guide_do(Schedule::next_day)));
    guide.on_now(|| with_ui(|ui| ui.guide_key(Action::Now)));
    guide.on_close(|| with_ui(Ui::close_guide));

    app.global::<CardBridge>().on_clicked(|index| {
        with_ui(|ui| ui.card_do(|c| c.choose(usize::try_from(index).unwrap_or(0))));
    });
    let grid = app.global::<GridBridge>();
    // Posted: it can be called while the screen that shows the grid is being set up.
    grid.on_fitted(|rows| {
        post(move |ui| ui.grid_fitted(usize::try_from(rows).unwrap_or(1)));
    });
    grid.on_cell_clicked(|row, cell| {
        if let (Ok(row), Ok(cell)) = (usize::try_from(row), usize::try_from(cell)) {
            with_ui(|ui| ui.grid_do(|g| g.choose(row, cell)));
        }
    });
    grid.on_cell_data(|row, cell| {
        if let (Ok(row), Ok(cell)) = (usize::try_from(row), usize::try_from(cell)) {
            with_ui(|ui| ui.grid_do(|g| g.choose_data(row, cell)));
        }
    });
    grid.on_scrolled(|rows, half_hours| {
        with_ui(|ui| {
            ui.grid_do(|g| {
                let rows = g.scroll_rows(rows);
                match g.scroll_hours(half_hours) {
                    GridEffect::None => rows,
                    effect => effect,
                }
            });
        });
    });
    grid.on_previous_folder(|| with_ui(|ui| ui.grid_do(Grid::previous_folder)));
    grid.on_next_folder(|| with_ui(|ui| ui.grid_do(Grid::next_folder)));
    grid.on_now(|| with_ui(|ui| ui.grid_key(Action::Now)));
    grid.on_close(|| with_ui(Ui::close_grid));
    app.global::<BrowseBridge>()
        .on_guide(|| with_ui(Ui::open_grid));

    let search = app.global::<SearchBridge>();
    search.on_query_edited(|text| {
        with_ui(|ui| ui.search_do(|s| s.set_query(text.as_str())));
    });
    search.on_set_group_scope(|group| {
        with_ui(|ui| {
            ui.search_do(|s| {
                s.focus(SearchFocus::Scope);
                let scope = match (group, s.group()) {
                    (true, Some(g)) => tolocha_core::search::Scope::Group(g),
                    _ => tolocha_core::search::Scope::All,
                };
                match s.set_scope(scope) {
                    SearchEffect::None => SearchEffect::Changed,
                    other => other,
                }
            });
        });
    });
    search.on_field_clicked(|| {
        with_ui(|ui| {
            ui.search_do(|s| {
                s.focus(SearchFocus::Field);
                SearchEffect::None
            });
        });
    });
    search.on_result_clicked(|i| {
        with_ui(|ui| ui.search_do(|s| s.select_result(usize::try_from(i).unwrap_or(0))));
    });
    search.on_result_menu(|i| {
        with_ui(|ui| ui.search_do(|s| s.context_menu_at(usize::try_from(i).unwrap_or(0))));
    });
    search.on_close(|| with_ui(|ui| ui.search_do(|_| SearchEffect::Close)));
    let weak = app.as_weak();
    search.on_release_focus(move || {
        if let Some(app) = weak.upgrade() {
            app.invoke_release_focus();
        }
    });
    // Also the "Groups" button of the list over the video, so it goes through the context.
    browse.on_back(|| {
        with_ui(|ui| {
            ui.dispatch(KeyPress::plain(Key::Back));
        });
    });
}

fn field_from(field: FormField) -> Field {
    match field {
        FormField::Kind => Field::Kind,
        FormField::Source => Field::Source,
        FormField::Name => Field::Name,
        FormField::UserAgent => Field::UserAgent,
        FormField::Referrer => Field::Referrer,
        FormField::Guide => Field::Guide,
        FormField::GuideUrl => Field::GuideUrl,
        FormField::Cancel => Field::Cancel,
        FormField::Save => Field::Save,
    }
}

impl Ui {
    fn window(&self) -> Option<AppWindow> {
        self.app.upgrade()
    }

    fn set_screen(&self, screen: Screen) {
        if let Some(app) = self.window() {
            app.global::<AppState>().set_screen(screen);
            app.invoke_release_focus();
        }
    }

    /// Opens the active playlist from its cached snapshot before the first frame (FR-010).
    pub(super) fn start(&mut self) {
        let playlists = self.services.store.playlists().unwrap_or_else(|err| {
            log::error!("could not read playlists: {err}");
            Vec::new()
        });
        let active = self
            .settings
            .active_playlist
            .and_then(|id| playlists.iter().find(|p| p.id == id))
            .or_else(|| playlists.iter().max_by_key(|p| p.last_used_at));
        let Some(playlist) = active else {
            self.show_welcome();
            return;
        };
        let (id, name) = (playlist.id, playlist.name.as_str().to_owned());
        match self.services.library.cached_snapshot(id) {
            Ok(Some(snapshot)) => {
                self.show_browse(id, name, snapshot);
                self.offer_resume();
            }
            Ok(None) | Err(_) => self.load_in_background(id, name),
        }
    }

    /// No usable cache: load from the source on a worker.
    fn load_in_background(&mut self, id: PlaylistId, name: String) {
        self.view = View::Loading;
        self.set_screen(Screen::Loading);
        // Counts as this session's refresh: the scheduler must not load it a second time.
        self.refreshing.insert(id);
        let library = Arc::clone(&self.services.library);
        self.services.workers.run(move || {
            let result = library.load(id, &CancelToken::new(), &mut |_| {});
            post(move |ui| match result {
                Ok(loaded) => {
                    ui.refreshing.remove(&id);
                    ui.show_browse(id, name, loaded.snapshot);
                    ui.offer_resume();
                }
                Err(err) => {
                    ui.refreshing.remove(&id);
                    log::warn!("could not load the active playlist: {err}");
                    ui.show_welcome();
                    ui.push_notices([Notice::RefreshFailed]);
                }
            });
        });
    }

    fn show_welcome(&mut self) {
        self.view = View::Welcome;
        self.present_welcome();
        self.set_screen(Screen::Welcome);
    }

    fn present_welcome(&self) {
        if let Some(app) = self.window() {
            app.global::<WelcomeBridge>()
                .set_focused(i32::try_from(self.welcome_focus).unwrap_or(0));
        }
    }

    /// A new device goes straight to the code that another one shows (SC-006).
    fn join_from_welcome(&mut self) {
        self.open_sharing();
        self.sharing_do(|v| v.start(Then::Enter));
    }

    fn import_from_welcome(&mut self) {
        self.open_backup();
        self.backup_do(BackupView::start_import);
    }

    fn show_browse(&mut self, id: PlaylistId, name: String, snapshot: Arc<PlaylistSnapshot>) {
        let Some(app) = self.window() else { return };
        let compact = self.form_factor == FormFactor::Compact;
        match self.browse.as_mut() {
            Some(state) => {
                if state.playlist == id {
                    state.browse.set_snapshot(Arc::clone(&snapshot));
                } else {
                    state.browse = Browse::with_hidden(
                        Arc::clone(&snapshot),
                        manage::hidden_groups(&*self.services.store, id),
                        compact,
                    );
                    (state.favorites, state.history) = personal::load(&*self.services.store, id);
                }
                state.index = None;
                state.browse.set_compact(compact);
                state.models.reload(&state.browse);
                state.playlist = id;
                state.name = name;
            }
            None => {
                let browse = Browse::with_hidden(
                    Arc::clone(&snapshot),
                    manage::hidden_groups(&*self.services.store, id),
                    compact,
                );
                let models = BrowseModels::install(&app, &browse);
                let (favorites, history) = personal::load(&*self.services.store, id);
                self.browse = Some(BrowseState {
                    browse,
                    models,
                    playlist: id,
                    name,
                    index: None,
                    favorites,
                    history,
                });
            }
        }
        self.update_logo_headers();
        self.load_progress(id);
        self.refresh_personal();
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
        if let Some(state) = &self.browse {
            present::browse(&app, &state.browse, &state.name);
        }
        self.view = View::Browse;
        self.set_screen(Screen::Browse);
        self.guide_show();
        self.guide_check();
    }

    /// Logos are requested with the headers of the shown playlist (FR-022b).
    fn update_logo_headers(&self) {
        let headers = self.playlist_headers();
        self.logos.set_headers(LogoHeaders {
            user_agent: headers.user_agent,
            referrer: headers.referrer,
        });
    }

    fn logo_arrived(&self, url: &str) {
        if let Some(state) = &self.browse {
            state.models.channels.logo_arrived(url);
        }
        if let Some(results) = &self.results {
            results.logo_arrived(url);
        }
    }

    fn open_form(&mut self) {
        let taken = self
            .services
            .store
            .playlists()
            .unwrap_or_default()
            .iter()
            .map(|p: &StoredPlaylist| p.name.uniqueness_key())
            .collect::<Vec<_>>();
        let form = PlaylistForm::new(taken);
        if let Some(app) = self.window() {
            present::form(&app, &form, true);
            app.global::<FormBridge>().set_copy_of("".into());
        }
        self.view = View::Form {
            form: Box::new(form),
            cancel: None,
            back_to_playlists: false,
        };
        self.set_screen(Screen::Form);
    }

    fn close_form(&mut self) {
        if matches!(
            self.view,
            View::Form {
                back_to_playlists: true,
                ..
            }
        ) {
            self.open_playlists();
        } else if self.browse.is_some() {
            self.view = View::Browse;
            self.set_screen(Screen::Browse);
        } else {
            self.show_welcome();
        }
    }

    fn edit_form(&mut self, edit: impl FnOnce(&mut PlaylistForm)) {
        let app = self.window();
        if let View::Form { form, .. } = &mut self.view {
            edit(form);
            if let Some(app) = app {
                present::form(&app, form, false);
            }
        }
    }

    fn on_key(&mut self, text: &str, shift: bool, ctrl: bool, repeat: bool) -> bool {
        let Some(key) = Key::from_slint(text) else {
            return false;
        };
        let press = KeyPress { key, shift, ctrl };
        self.playback.key_repeat = repeat;
        // Held letters and Space act once; arrows keep repeating, and text is typed.
        if repeat && matches!(key, Key::Char(_) | Key::Space | Key::Pause) && !self.text_focused() {
            return true;
        }
        if key == Key::Enter {
            // A held "OK" must not fire again and again.
            if repeat {
                return true;
            }
            if self.row_has_menu() {
                self.hold_ok();
                return true;
            }
        }
        self.long_press.cancel();
        self.dispatch(press)
    }

    /// A text field has the focus: printable keys are typed, not actions.
    fn text_focused(&self) -> bool {
        match &self.view {
            View::Form { form, .. } => form.text_focused(),
            View::Search(search) => search.text_focused(),
            View::Backup(view) => view.text_focused(),
            View::Sharing(view) => view.text_focused(),
            _ => false,
        }
    }

    /// "OK" on a channel row can be held to get the menu, so it waits for the release.
    fn row_has_menu(&self) -> bool {
        self.confirm.is_none()
            && self.menu.is_none()
            // Over the rows, the guide takes the key.
            && !self.guide_in_front()
            && self.notifications.current().is_none_or(|n| !n.is_dialog())
            && self.row_focused()
    }

    fn row_focused(&self) -> bool {
        if let View::Search(search) = &self.view {
            return matches!(search.focused(), SearchFocus::Result(_));
        }
        (matches!(self.view, View::Browse)
            || self.player_input_context() == Some(InputContext::SideList))
            && self.browse.as_ref().is_some_and(|s| {
                !s.browse.moving()
                    && s.browse.column() == Column::Channels
                    && s.browse.focused_target().is_some()
            })
    }

    fn hold_ok(&mut self) {
        self.long_press.press();
        self.hold_timer
            .start(slint::TimerMode::SingleShot, HOLD, || {
                with_ui(|ui| {
                    if let Some(action) = ui.long_press.timeout() {
                        ui.row_do(action);
                    }
                });
            });
    }

    fn on_key_released(&mut self, text: &str) {
        let key = Key::from_slint(text);
        if matches!(key, Some(Key::Left | Key::Right)) {
            self.player_arrow_released();
        }
        if key == Some(Key::Enter)
            && let Some(action) = self.long_press.release()
        {
            self.hold_timer.stop();
            self.row_do(action);
        }
    }

    /// An action on the focused row, of the list or of the search.
    fn row_do(&mut self, action: Action) {
        if matches!(self.view, View::Search(_)) {
            self.search_do(|s| s.apply(action));
        } else {
            self.browse_select(|b| b.apply(action));
        }
    }

    /// A key, or a pointer gesture standing for one, in the current context.
    fn dispatch(&mut self, press: KeyPress) -> bool {
        if self.confirm.is_some() {
            if let Some(action) = map_key(press, InputContext::Browse) {
                self.confirm_do(action);
            }
            return true;
        }
        if self.menu.is_none() && self.card_open() {
            if let Some(action) = map_key(press, InputContext::Guide) {
                self.card_do(|c| c.apply(action));
            }
            return true;
        }
        if self.menu.is_none() && self.guides.panel.is_none() && self.guides.grid.is_some() {
            if let Some(action) = map_key(press, InputContext::Guide) {
                self.grid_key(action);
            }
            return true;
        }
        if self.menu.is_none() && self.guides.panel.is_some() {
            if let Some(action) = map_key(press, InputContext::Guide) {
                self.guide_key(action);
            }
            return true;
        }
        if self.menu.is_some() {
            if let Some(action) = map_key(press, InputContext::Browse) {
                self.menu_do(|m| m.apply(action));
            }
            return true;
        }
        if self.notifications.current().is_some_and(Notice::is_dialog) {
            if matches!(
                map_key(press, InputContext::Browse),
                Some(Action::Activate | Action::Back)
            ) {
                self.dismiss_notice();
            }
            return true;
        }
        let context = match &self.view {
            _ if self.text_focused() => InputContext::TextInput,
            View::Player(_) => self
                .player_input_context()
                .unwrap_or(InputContext::Playback),
            View::Browse if self.browse.as_ref().is_some_and(|s| s.browse.moving()) => {
                InputContext::Moving
            }
            _ => InputContext::Browse,
        };
        let Some(action) = map_key(press, context) else {
            return false;
        };
        // Every desktop screen takes it; Android has no windows to speak of (FR-001).
        if action == Action::ToggleFullscreen {
            if !cfg!(target_os = "android") {
                self.toggle_fullscreen();
            }
            return true;
        }
        match &mut self.view {
            View::Loading => false,
            View::Welcome => match action {
                Action::Activate => {
                    match self.welcome_focus {
                        0 => self.open_form(),
                        1 => self.join_from_welcome(),
                        _ => self.import_from_welcome(),
                    }
                    true
                }
                Action::MoveFocus(direction) => {
                    self.welcome_focus = match direction {
                        Direction::Left | Direction::Up | Direction::Previous => {
                            self.welcome_focus.saturating_sub(1)
                        }
                        Direction::Right | Direction::Down | Direction::Next => {
                            (self.welcome_focus + 1).min(2)
                        }
                    };
                    self.present_welcome();
                    true
                }
                _ => false,
            },
            View::Form { form, .. } => {
                let effect = form.apply(action);
                self.form_effect(effect);
                effect != FormEffect::None
            }
            View::Browse => {
                self.browse_select(|b| b.apply(action));
                true
            }
            View::Playlists(_) => {
                self.playlists_do(|v| v.apply(action));
                true
            }
            View::Settings(_) => {
                self.settings_do(|v| v.apply(action));
                true
            }
            View::About => {
                self.about_do(|a| a.apply(action));
                true
            }
            View::Backup(_) => {
                self.backup_do(|v| v.apply(action));
                true
            }
            View::Sharing(_) => {
                self.sharing_do(|v| v.apply(action));
                true
            }
            View::Player(_) => {
                self.player_do(|p| p.apply(action));
                true
            }
            View::Search(_) => {
                let mut handled = false;
                self.search_do(|s| {
                    let effect = s.apply(action);
                    handled = effect != SearchEffect::None;
                    effect
                });
                handled
            }
        }
    }

    fn form_effect(&mut self, effect: FormEffect) {
        match effect {
            FormEffect::None => {}
            FormEffect::Changed => self.edit_form(|_| {}),
            FormEffect::PickFile => self.pick_file(),
            FormEffect::Submit => {
                if matches!(&self.view, View::Form { form, .. } if form.editing().is_some()) {
                    self.submit_edit();
                } else {
                    self.submit();
                }
            }
            FormEffect::Close => self.close_form(),
            FormEffect::CancelLoad => {
                if let View::Form {
                    cancel: Some(cancel),
                    ..
                } = &self.view
                {
                    cancel.cancel();
                }
            }
        }
    }

    fn pick_file(&mut self) {
        if !matches!(&self.view, View::Form { form, .. } if !form.is_loading()) {
            return;
        }
        let picker = Arc::clone(&self.services.picker);
        self.services.workers.run(move || {
            let picked = picker.pick_playlist();
            post(move |ui| {
                if let Some(file) = picked {
                    ui.edit_form(|form| {
                        form.set_picked(file);
                        form.focus(Field::Name);
                    });
                }
            });
        });
    }

    fn submit(&mut self) {
        let app = self.window();
        let View::Form { form, cancel, .. } = &mut self.view else {
            return;
        };
        let submitted = form.submit();
        if let Some(app) = &app {
            present::form(app, form, false);
        }
        let Ok(new) = submitted else { return };
        let token = CancelToken::new();
        *cancel = Some(token.clone());
        let library = Arc::clone(&self.services.library);
        self.services.workers.run(move || {
            let mut reported = 0;
            let mut progress = |p: LoadProgress| {
                if p.bytes >= reported + PROGRESS_STEP {
                    reported = p.bytes;
                    post(move |ui| ui.edit_form(|f| f.progress(p.bytes)));
                }
            };
            let result = library.add(new, &token, &mut progress);
            post(move |ui| ui.on_added(result));
        });
    }

    fn on_added(&mut self, result: Result<Added, AddError>) {
        match result {
            Ok(added) => {
                self.settings.active_playlist = Some(added.id);
                if let Err(err) = self.services.store.save_settings(&self.settings) {
                    log::warn!("could not save settings: {err}");
                }
                if let Err(err) = self.services.store.touch_used(added.id, SystemClock.now()) {
                    log::warn!("could not mark playlist as used: {err}");
                }
                let name = self
                    .services
                    .store
                    .playlists()
                    .unwrap_or_default()
                    .into_iter()
                    .find(|p| p.id == added.id)
                    .map(|p| p.name.as_str().to_owned())
                    .unwrap_or_default();
                log::info!("playlist added: {}", added.outcome_summary());
                self.show_browse(added.id, name, Arc::clone(&added.snapshot));
                self.push_notices(after_load(
                    &added.outcome,
                    added.show_insecure_secret_warning,
                ));
            }
            Err(err) => {
                if !matches!(err, AddError::Load(LoadError::Cancelled)) {
                    log::warn!("adding a playlist failed: {err}");
                }
                self.edit_form(|form| form.failed(&err));
            }
        }
    }

    fn browse_select(&mut self, f: impl FnOnce(&mut Browse) -> BrowseEffect) {
        let Some(app) = self.window() else { return };
        let Some(state) = self.browse.as_mut() else {
            return;
        };
        match f(&mut state.browse) {
            BrowseEffect::None | BrowseEffect::Exit => {}
            BrowseEffect::Changed => present::browse(&app, &state.browse, &state.name),
            BrowseEffect::GroupChanged => {
                state.models.group_changed(&state.browse);
                present::browse(&app, &state.browse, &state.name);
            }
            BrowseEffect::Play(index) => {
                present::browse(&app, &state.browse, &state.name);
                self.play(index);
            }
            BrowseEffect::ToggleFavorite { key, name } => self.toggle_favorite(key, &name),
            BrowseEffect::ContextMenu(target) => self.open_menu(target),
            BrowseEffect::Reordered(keys) => self.reorder_favorites(&keys),
            BrowseEffect::TopBar(TopBarItem::Playlists) => self.open_playlists(),
            BrowseEffect::TopBar(TopBarItem::Settings) => self.open_settings(),
            BrowseEffect::TopBar(TopBarItem::Guide) => self.open_grid(),
            BrowseEffect::TopBar(TopBarItem::Search) | BrowseEffect::OpenSearch => {
                self.open_search();
            }
        }
    }

    /// Opens the search over the shown playlist (FR-023).
    fn open_search(&mut self) {
        let Some(app) = self.window() else { return };
        let Some(state) = self.browse.as_ref() else {
            return;
        };
        let snapshot = Arc::clone(state.browse.snapshot());
        let group = state.browse.current_group_index();
        let group_name = group
            .and_then(|g| snapshot.groups.get(g as usize))
            .map(|g| g.name.clone())
            .unwrap_or_default();
        let results = Rc::clone(
            self.results
                .get_or_insert_with(|| Rc::new(ResultsModel::new(Arc::clone(&snapshot)))),
        );
        results.set(snapshot, Vec::new());
        present::open_search(&app, &results, &group_name);
        let view = SearchView::open(group);
        present::search(&app, &view);
        self.view = View::Search(view);
        self.set_screen(Screen::Search);
    }

    /// Applies `f` to the search view and carries out its effect.
    fn search_do(&mut self, f: impl FnOnce(&mut SearchView) -> SearchEffect) {
        let Some(app) = self.window() else { return };
        let View::Search(view) = &mut self.view else {
            return;
        };
        match f(view) {
            SearchEffect::None => {}
            SearchEffect::Changed => {
                // An emptied query clears the list without a search.
                if view.results().is_empty()
                    && let Some(results) = &self.results
                {
                    results.clear();
                }
                present::search(&app, view);
            }
            SearchEffect::Query {
                generation,
                query,
                scope,
            } => {
                present::search(&app, view);
                let Some(state) = self.browse.as_mut() else {
                    return;
                };
                let index = Arc::clone(state.index.get_or_insert_with(|| {
                    Arc::new(SearchIndex::build(Arc::clone(state.browse.snapshot())))
                }));
                let request = SearchRequest {
                    query,
                    scope,
                    hidden: state.browse.hidden_mask(),
                    generation,
                };
                self.services
                    .search
                    .submit(index, request, |generation, results| {
                        post(move |ui| ui.search_results(generation, results));
                    });
            }
            SearchEffect::Play(channel) => {
                self.close_search();
                self.browse_select(|b| b.reveal(channel));
                self.play(channel);
            }
            SearchEffect::ContextMenu { row, channel } => {
                present::search(&app, view);
                let found = self
                    .browse
                    .as_ref()
                    .and_then(|s| s.browse.snapshot().channel(channel));
                if let Some(c) = found {
                    let target = Target {
                        key: c.key.clone(),
                        name: c.name.clone(),
                        channel: Some(channel),
                        group: GroupRef::Playlist(c.group as usize),
                        row,
                    };
                    self.open_menu(target);
                }
            }
            SearchEffect::Close => self.close_search(),
        }
    }

    fn search_results(&mut self, generation: u64, results: Vec<u32>) {
        log::debug!("search #{generation}: {} results", results.len());
        let Some(app) = self.window() else { return };
        let View::Search(view) = &mut self.view else {
            return;
        };
        if !view.results_arrived(generation, results) {
            return;
        }
        if let (Some(model), Some(state)) = (&self.results, &self.browse) {
            model.set(Arc::clone(state.browse.snapshot()), view.results().to_vec());
        }
        present::search(&app, view);
    }

    fn close_search(&mut self) {
        self.services.search.cancel();
        if let Some(results) = &self.results {
            results.clear();
        }
        self.view = View::Browse;
        self.set_screen(Screen::Browse);
        if let (Some(app), Some(state)) = (self.window(), &self.browse) {
            present::browse(&app, &state.browse, &state.name);
        }
    }

    fn on_resized(&mut self, width: f32) {
        let form_factor = form_factor::detect(crate::platform::is_television(), width);
        if form_factor == self.form_factor {
            return;
        }
        self.form_factor = form_factor;
        let Some(app) = self.window() else { return };
        app.global::<Theme>().set_form_factor(form_factor);
        if let Some(state) = self.browse.as_mut() {
            state.browse.set_compact(form_factor == FormFactor::Compact);
            present::browse(&app, &state.browse, &state.name);
        }
    }

    fn push_notices(&mut self, notices: impl IntoIterator<Item = Notice>) {
        self.notifications.extend(notices, Instant::now());
        self.show_notice();
    }

    fn dismiss_notice(&mut self) {
        self.notifications.dismiss(Instant::now());
        self.show_notice();
    }

    fn poll_notices(&mut self) {
        self.notifications.poll(Instant::now());
        self.show_notice();
    }

    fn show_notice(&self) {
        let Some(app) = self.window() else { return };
        present::notice(
            &app,
            self.notifications.current(),
            self.confirm.as_ref().map(|p| (&p.kind, p.confirm)),
        );
        // What is shared is deleted on every device.
        app.global::<AppState>()
            .set_dialog_shared(self.settings.sharing);
        if let Some(deadline) = self.notifications.deadline() {
            let wait = deadline.saturating_duration_since(Instant::now());
            slint::Timer::single_shot(wait, || with_ui(Ui::poll_notices));
        }
    }
}

/// Summary for the log, without the source (constitution VII).
trait OutcomeSummary {
    fn outcome_summary(&self) -> String;
}

impl OutcomeSummary for Added {
    fn outcome_summary(&self) -> String {
        format!("id {} {:?}", self.id.0, self.outcome)
    }
}

/// Debug builds: saves a picture of the window after the first frames, then quits.
fn schedule_snapshot(app: &AppWindow, path: PathBuf) {
    let weak = app.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(1500), move || {
        if let Some(app) = weak.upgrade() {
            match app.window().take_snapshot() {
                Ok(buffer) => {
                    if let Err(err) = crate::diagnostics::write_ppm(&path, &buffer) {
                        log::error!("could not write snapshot: {err}");
                    }
                }
                Err(err) => log::error!("could not take snapshot: {err}"),
            }
            let _ = app.hide();
            let _ = slint::quit_event_loop();
        }
    });
}
