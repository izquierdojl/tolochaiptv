//! Wiring of the services, the controllers and the window (T036, T062).
//!
//! Controller state lives on the UI thread in [`Ui`]; workers report back through
//! `slint::invoke_from_event_loop`, which runs the result on the UI thread.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use slint::ComponentHandle;
use tolocha_core::library::{AddError, Added, Library, LoadProgress};
use tolocha_core::model::{LoadError, PlaylistId, Settings, Timestamp};
use tolocha_core::ports::{CancelToken, Clock, Store, StoredPlaylist};
use tolocha_core::snapshot::PlaylistSnapshot;
use tolocha_ui::controllers::browse::{Browse, BrowseEffect, TopBarItem};
use tolocha_ui::controllers::notifications::{Notice, Notifications, after_load};
use tolocha_ui::controllers::playlist_form::{Field, FormEffect, PlaylistForm, SourceKind};
use tolocha_ui::file_picker::FilePicker;
use tolocha_ui::form_factor::{self, FormFactor};
use tolocha_ui::input::{Action, InputContext, Key, KeyPress, map_key};
use tolocha_ui::present::{self, BrowseModels};
use tolocha_ui::{
    AppState, AppWindow, BrowseBridge, FormBridge, FormField, Screen, Theme, WelcomeBridge,
};

use crate::workers::Workers;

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
    pub workers: Workers,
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
}

enum View {
    Loading,
    Welcome,
    Form {
        form: PlaylistForm,
        cancel: Option<CancelToken>,
    },
    Browse,
}

struct BrowseState {
    browse: Browse,
    models: BrowseModels,
    playlist: PlaylistId,
    name: String,
}

struct Ui {
    app: slint::Weak<AppWindow>,
    services: Services,
    settings: Settings,
    view: View,
    browse: Option<BrowseState>,
    notifications: Notifications,
    form_factor: FormFactor,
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

pub fn run(services: Services, settings: Settings, options: Options) -> Result<(), String> {
    let app = AppWindow::new().map_err(|e| e.to_string())?;
    if let Err(err) = slint::select_bundled_translation(settings.language.code()) {
        log::warn!("translation not selected: {err:?}");
    }

    let ui = Rc::new(RefCell::new(Ui {
        app: app.as_weak(),
        services,
        settings,
        view: View::Loading,
        browse: None,
        notifications: Notifications::default(),
        form_factor: FormFactor::Desktop,
    }));
    UI.with(|cell| *cell.borrow_mut() = Some(Rc::clone(&ui)));

    connect(&app);
    with_ui(Ui::start);
    if options.open_form {
        with_ui(Ui::open_form);
    }

    if let Some(path) = options.snapshot {
        schedule_snapshot(&app, path);
    }
    let result = app.run().map_err(|e| e.to_string());
    UI.with(|cell| cell.borrow_mut().take());
    result
}

fn connect(app: &AppWindow) {
    app.on_key(|text, shift, ctrl, repeat| {
        let mut handled = false;
        with_ui(|ui| handled = ui.on_key(&text, shift, ctrl, repeat));
        handled
    });
    app.on_resized(|width| with_ui(|ui| ui.on_resized(width)));

    let state = app.global::<AppState>();
    state.on_dialog_confirmed(|| with_ui(Ui::dismiss_notice));

    app.global::<WelcomeBridge>()
        .on_add_playlist(|| with_ui(Ui::open_form));

    let form = app.global::<FormBridge>();
    form.on_url_edited(|text| with_ui(|ui| ui.edit_form(|f| f.set_url(text.as_str()))));
    form.on_name_edited(|text| with_ui(|ui| ui.edit_form(|f| f.set_name(text.as_str()))));
    form.on_user_agent_edited(|text| {
        with_ui(|ui| ui.edit_form(|f| f.set_user_agent(text.as_str())));
    });
    form.on_referrer_edited(|text| {
        with_ui(|ui| ui.edit_form(|f| f.set_referrer(text.as_str())));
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
    browse.on_add_playlist(|| with_ui(Ui::open_form));
    browse.on_back(|| with_ui(|ui| ui.browse_select(|b| b.apply(Action::Back))));
}

fn field_from(field: FormField) -> Field {
    match field {
        FormField::Kind => Field::Kind,
        FormField::Source => Field::Source,
        FormField::Name => Field::Name,
        FormField::UserAgent => Field::UserAgent,
        FormField::Referrer => Field::Referrer,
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
    fn start(&mut self) {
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
            Ok(Some(snapshot)) => self.show_browse(id, name, snapshot),
            Ok(None) | Err(_) => self.load_in_background(id, name),
        }
    }

    /// No usable cache: load from the source on a worker.
    fn load_in_background(&mut self, id: PlaylistId, name: String) {
        self.view = View::Loading;
        self.set_screen(Screen::Loading);
        let library = Arc::clone(&self.services.library);
        self.services.workers.run(move || {
            let result = library.load(id, &CancelToken::new(), &mut |_| {});
            post(move |ui| match result {
                Ok(loaded) => ui.show_browse(id, name, loaded.snapshot),
                Err(err) => {
                    log::warn!("could not load the active playlist: {err}");
                    ui.show_welcome();
                    ui.push_notices([Notice::RefreshFailed]);
                }
            });
        });
    }

    fn show_welcome(&mut self) {
        self.view = View::Welcome;
        self.set_screen(Screen::Welcome);
    }

    fn show_browse(&mut self, id: PlaylistId, name: String, snapshot: Arc<PlaylistSnapshot>) {
        let Some(app) = self.window() else { return };
        let compact = self.form_factor == FormFactor::Compact;
        match self.browse.as_mut() {
            Some(state) => {
                if state.playlist == id {
                    state.browse.set_snapshot(snapshot);
                } else {
                    state.browse = Browse::new(snapshot, compact);
                }
                state.browse.set_compact(compact);
                state.models.reload(&state.browse);
                state.playlist = id;
                state.name = name;
            }
            None => {
                let browse = Browse::new(snapshot, compact);
                let models = BrowseModels::install(&app, &browse);
                self.browse = Some(BrowseState {
                    browse,
                    models,
                    playlist: id,
                    name,
                });
            }
        }
        if let Some(state) = &self.browse {
            present::browse(&app, &state.browse, &state.name);
        }
        self.view = View::Browse;
        self.set_screen(Screen::Browse);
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
        }
        self.view = View::Form { form, cancel: None };
        self.set_screen(Screen::Form);
    }

    fn close_form(&mut self) {
        if self.browse.is_some() {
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

    fn on_key(&mut self, text: &str, shift: bool, ctrl: bool, _repeat: bool) -> bool {
        let Some(key) = Key::from_slint(text) else {
            return false;
        };
        let press = KeyPress { key, shift, ctrl };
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
            View::Form { form, .. } if form.text_focused() => InputContext::TextInput,
            _ => InputContext::Browse,
        };
        let Some(action) = map_key(press, context) else {
            return false;
        };
        match &mut self.view {
            View::Loading => false,
            View::Welcome => match action {
                Action::Activate => {
                    self.open_form();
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
        }
    }

    fn form_effect(&mut self, effect: FormEffect) {
        match effect {
            FormEffect::None => {}
            FormEffect::Changed => self.edit_form(|_| {}),
            FormEffect::PickFile => self.pick_file(),
            FormEffect::Submit => self.submit(),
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
        let View::Form { form, cancel } = &mut self.view else {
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
                // Playback arrives with user story 2.
                log::info!("play channel #{index} requested");
            }
            BrowseEffect::TopBar(TopBarItem::AddPlaylist) => self.open_form(),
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
        present::notice(&app, self.notifications.current());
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
