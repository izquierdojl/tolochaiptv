//! Copies controller state into the Slint globals. The views hold no state of their own.

use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, VecModel};
use tolocha_core::guide::GuideError;
use tolocha_core::model::CertificateProblem;

use tolocha_core::tracks::{Track, TrackKind};

use crate::PlayerBridge;
use crate::controllers::backup::{BackupError, BackupFocus, BackupPage, BackupView, Outcome};
use crate::controllers::browse::{Browse, Column, GroupRef};
use crate::controllers::card::{Card, CardButton};
use crate::controllers::confirm::{Confirm, ConfirmKind};
use crate::controllers::context_menu::{ContextMenu, MenuItem};
use crate::controllers::grid::{Grid, SPAN};
use crate::controllers::guide::{DayName, Schedule};
use crate::controllers::notifications::Notice;
use crate::controllers::player::{
    ErrorButton, InfoField, Layer, MenuEntry, MenuMessage, Player, PlayerNotice, Status,
};
use crate::controllers::playlist_form::{
    Field, FormError, FormState, GuideKind, PlaylistForm, SourceKind,
};
use crate::controllers::playlists::{GuideStatus, PlaylistsFocus, PlaylistsView, RowStatus};
use crate::controllers::search::{SearchFocus, SearchView};
use crate::controllers::settings::SettingsView;
use crate::controllers::sharing::{SharingFocus, SharingPage, SharingProblem, SharingView};
use crate::guide_view;
use crate::models::{ChannelsModel, GroupsModel, ResultsModel};
use crate::{
    AgoUnit, AppState, AppWindow, BrowseBridge, BrowseColumn, DialogKind, FormBridge,
    FormErrorKind, FormField, GroupKind, MenuBridge, MenuItemKind, PlaylistItem, PlaylistStatus,
    PlaylistsBridge, RefreshKind, SearchBridge, SearchFocusKind, SettingsBridge, SettingsFocusKind,
    SettingsGroup, ToastKind,
};
use tolocha_core::guide::Programme;

/// Updates the form view. `with_text` also overwrites the text fields (when the form opens);
/// otherwise they keep what the user is typing.
pub fn form(app: &AppWindow, form: &PlaylistForm, with_text: bool) {
    let bridge = app.global::<FormBridge>();
    bridge.set_editing(form.editing().is_some());
    if with_text {
        bridge.set_url(form.url().into());
        bridge.set_name(form.name().into());
        bridge.set_user_agent(form.user_agent().into());
        bridge.set_referrer(form.referrer().into());
        bridge.set_guide_url(form.guide_url().into());
    }
    bridge.set_guide(match form.guide() {
        GuideKind::Declared => crate::GuideChoiceKind::Declared,
        GuideKind::Custom => crate::GuideChoiceKind::Custom,
        GuideKind::Off => crate::GuideChoiceKind::Off,
    });
    bridge.set_file_mode(form.kind() == SourceKind::File);
    bridge.set_picked_name(
        form.picked()
            .map(crate::file_picker::PickedFile::display_name)
            .unwrap_or_default()
            .into(),
    );
    bridge.set_name_placeholder(form.proposed_name().unwrap_or_default().into());
    let (loading, bytes) = match form.state() {
        FormState::Editing => (false, 0),
        FormState::Loading { bytes } => (true, bytes),
    };
    bridge.set_loading(loading);
    bridge.set_loaded_kib(i32::try_from(bytes / 1024).unwrap_or(i32::MAX));
    let (error, status) = form_error(form.error());
    bridge.set_error(error);
    bridge.set_http_status(i32::from(status));
    bridge.set_focused(match form.focused() {
        Field::Kind => FormField::Kind,
        Field::Source => FormField::Source,
        Field::Name => FormField::Name,
        Field::UserAgent => FormField::UserAgent,
        Field::Referrer => FormField::Referrer,
        Field::Guide => FormField::Guide,
        Field::GuideUrl => FormField::GuideUrl,
        Field::Cancel => FormField::Cancel,
        Field::Save => FormField::Save,
    });
}

fn form_error(error: Option<FormError>) -> (FormErrorKind, u16) {
    let Some(error) = error else {
        return (FormErrorKind::None, 0);
    };
    let kind = match error {
        FormError::MissingUrl => FormErrorKind::MissingUrl,
        FormError::InvalidUrl => FormErrorKind::InvalidUrl,
        FormError::MissingFile => FormErrorKind::MissingFile,
        FormError::MissingGuideUrl => FormErrorKind::MissingGuideUrl,
        FormError::InvalidGuideUrl => FormErrorKind::InvalidGuideUrl,
        FormError::NameTooLong => FormErrorKind::NameTooLong,
        FormError::DuplicateName => FormErrorKind::DuplicateName,
        FormError::Unreachable => FormErrorKind::Unreachable,
        FormError::Timeout => FormErrorKind::Timeout,
        FormError::HttpStatus(code) => return (FormErrorKind::HttpStatus, code),
        FormError::NotM3u => FormErrorKind::NotM3u,
        FormError::LooksLikeStream => FormErrorKind::LooksLikeStream,
        FormError::Empty => FormErrorKind::Empty,
        FormError::Unreadable => FormErrorKind::Unreadable,
        FormError::Storage => FormErrorKind::Storage,
        FormError::Certificate(CertificateProblem::Expired) => FormErrorKind::CertExpired,
        FormError::Certificate(CertificateProblem::UnknownIssuer) => {
            FormErrorKind::CertUnknownIssuer
        }
        FormError::Certificate(CertificateProblem::NameMismatch) => FormErrorKind::CertNameMismatch,
        FormError::Certificate(CertificateProblem::Other) => FormErrorKind::CertOther,
    };
    (kind, 0)
}

/// Models of the browse view, created once per window and refilled on every change.
#[derive(Debug, Clone)]
pub struct BrowseModels {
    pub groups: Rc<GroupsModel>,
    pub channels: Rc<ChannelsModel>,
}

impl BrowseModels {
    pub fn install(app: &AppWindow, browse: &Browse) -> Self {
        let models = Self {
            groups: Rc::new(GroupsModel::new(browse)),
            channels: Rc::new(ChannelsModel::new(browse)),
        };
        let bridge = app.global::<BrowseBridge>();
        bridge.set_groups(ModelRc::from(models.groups.clone()));
        bridge.set_channels(ModelRc::from(models.channels.clone()));
        models
    }

    /// Refills both models (new snapshot).
    pub fn reload(&self, browse: &Browse) {
        self.groups.set(browse);
        self.group_changed(browse);
    }

    /// Refills the channels of the selected group.
    pub fn group_changed(&self, browse: &Browse) {
        self.channels.set(browse);
    }
}

/// Updates focus and selection of the browse view.
pub fn browse(app: &AppWindow, browse: &Browse, playlist_name: &str) {
    let bridge = app.global::<BrowseBridge>();
    bridge.set_playlist_name(playlist_name.into());
    bridge.set_group_index(i32::try_from(browse.group_index()).unwrap_or(0));
    bridge.set_channel_index(i32::try_from(browse.channel_index()).unwrap_or(0));
    bridge.set_column(match browse.column() {
        Column::TopBar => BrowseColumn::TopBar,
        Column::Resume => BrowseColumn::Resume,
        Column::Groups => BrowseColumn::Groups,
        Column::Channels => BrowseColumn::Channels,
    });
    bridge.set_show_guide(browse.has_guide());
    bridge.set_top_item(i32::try_from(browse.top_bar_index()).unwrap_or(0));
    bridge.set_compact(browse.compact());
    bridge.set_showing_channels(browse.showing_channels());
    bridge.set_moving(browse.moving());
    bridge.set_resume_name(
        browse
            .resume()
            .map(|e| e.name.as_str())
            .unwrap_or_default()
            .into(),
    );
    bridge.set_show_resume(browse.resume().is_some());
    bridge.set_group_kind(match browse.current_ref() {
        Some(GroupRef::Favorites) => GroupKind::Favorites,
        Some(GroupRef::Recent) => GroupKind::Recent,
        Some(GroupRef::Playlist(_)) | None => GroupKind::Playlist,
    });
}

/// Shows a notice, or hides both kinds with `None`.
/// A pending confirmation takes the dialog slot before notices.
pub fn notice(app: &AppWindow, notice: Option<Notice>, confirm: Option<(&ConfirmKind, Confirm)>) {
    let state = app.global::<AppState>();
    let (toast, count, dialog) = match notice {
        None => (ToastKind::None, 0, DialogKind::None),
        Some(Notice::SkippedEntries(n)) => (
            ToastKind::SkippedEntries,
            i32::try_from(n).unwrap_or(i32::MAX),
            DialogKind::None,
        ),
        Some(Notice::RefreshFailed) => (ToastKind::RefreshFailed, 0, DialogKind::None),
        Some(Notice::UpdateAvailable) => (ToastKind::UpdateAvailable, 0, DialogKind::None),
        Some(Notice::InsecureSecretStorage) => {
            (ToastKind::None, 0, DialogKind::InsecureSecretStorage)
        }
    };
    state.set_toast(toast);
    state.set_toast_count(count);
    match confirm {
        Some((kind, confirm)) => {
            state.set_dialog(match kind {
                ConfirmKind::ClearHistory => DialogKind::ClearHistory,
                ConfirmKind::GuideOffer(name) => {
                    state.set_dialog_subject(name.as_str().into());
                    DialogKind::GuideOffer
                }
                ConfirmKind::DeletePlaylist(name) => {
                    state.set_dialog_subject(name.as_str().into());
                    DialogKind::DeletePlaylist
                }
            });
            state.set_dialog_confirm_focused(confirm.confirm_focused());
        }
        None => state.set_dialog(dialog),
    }
}

/// Shows the context menu, or hides it with `None`.
pub fn menu(app: &AppWindow, menu: Option<&ContextMenu>) {
    let bridge = app.global::<MenuBridge>();
    let Some(menu) = menu else {
        bridge.set_open(false);
        return;
    };
    let items: Vec<MenuItemKind> = menu
        .items()
        .iter()
        .map(|item| match item {
            MenuItem::AddFavorite => MenuItemKind::AddFavorite,
            MenuItem::RemoveFavorite => MenuItemKind::RemoveFavorite,
            MenuItem::Move => MenuItemKind::Move,
            MenuItem::FromStart => MenuItemKind::FromStart,
            MenuItem::MarkWatched => MenuItemKind::MarkWatched,
            MenuItem::MarkUnwatched => MenuItemKind::MarkUnwatched,
            MenuItem::ClearHistory => MenuItemKind::ClearHistory,
            MenuItem::Schedule => MenuItemKind::Schedule,
        })
        .collect();
    bridge.set_items(ModelRc::new(VecModel::from(items)));
    bridge.set_title(menu.target().name.as_str().into());
    bridge.set_focused(i32::try_from(menu.focused()).unwrap_or(0));
    bridge.set_open(true);
}

/// Installs the results model of the search view and resets the field.
pub fn open_search(app: &AppWindow, results: &Rc<ResultsModel>, group_name: &str) {
    let bridge = app.global::<SearchBridge>();
    bridge.set_results(ModelRc::from(results.clone()));
    bridge.set_query("".into());
    bridge.set_group_name(group_name.into());
}

/// Updates focus, scope and status of the search view (results go through `ResultsModel`).
pub fn search(app: &AppWindow, view: &SearchView) {
    let bridge = app.global::<SearchBridge>();
    bridge.set_group_scope(matches!(
        view.scope(),
        tolocha_core::search::Scope::Group(_)
    ));
    bridge.set_can_scope_to_group(view.can_scope_to_group());
    bridge.set_searching(view.searching());
    bridge.set_no_results(view.no_results());
    let (focus, index) = match view.focused() {
        SearchFocus::Field => (SearchFocusKind::Field, 0),
        SearchFocus::Scope => (SearchFocusKind::Scope, 0),
        SearchFocus::Result(i) => (SearchFocusKind::Results, i),
    };
    bridge.set_focused(focus);
    bridge.set_result_index(i32::try_from(index).unwrap_or(0));
}

/// Shows the playlist switcher and manager.
fn guide_kind(status: GuideStatus) -> crate::GuideStatusKind {
    use crate::GuideStatusKind as K;
    match status {
        GuideStatus::None => K::None,
        GuideStatus::Pending => K::Pending,
        GuideStatus::Loading => K::Loading,
        GuideStatus::Ok => K::Ok,
        GuideStatus::UpdateToFind => K::UpdateToFind,
        GuideStatus::Failed(error) => match error {
            GuideError::Unreachable => K::Unreachable,
            GuideError::Timeout => K::Timeout,
            GuideError::HttpStatus(_) => K::HttpStatus,
            GuideError::Certificate(_) => K::Certificate,
            GuideError::NotAGuide => K::NotAGuide,
            GuideError::UnsupportedFormat => K::UnsupportedFormat,
            GuideError::TooLarge => K::TooLarge,
            GuideError::NoMatch => K::NoMatch,
            GuideError::NoSpace => K::NoSpace,
            GuideError::Io | GuideError::Cancelled => K::Failed,
        },
    }
}

pub fn playlists(app: &AppWindow, view: &PlaylistsView) {
    let bridge = app.global::<PlaylistsBridge>();
    let rows: Vec<PlaylistItem> = view
        .rows()
        .iter()
        .map(|r| {
            let (ago, unit) = match r.updated_minutes_ago {
                None => (0, AgoUnit::Never),
                Some(m) if m < 60 => (m, AgoUnit::Minutes),
                Some(m) if m < 24 * 60 => (m / 60, AgoUnit::Hours),
                Some(m) => (m / (24 * 60), AgoUnit::Days),
            };
            PlaylistItem {
                name: r.name.as_str().into(),
                copy_of: r.copy_of.as_str().into(),
                active: r.active,
                status: match r.status {
                    RowStatus::Ok => PlaylistStatus::Ok,
                    RowStatus::Updating => PlaylistStatus::Updating,
                    RowStatus::Failed => PlaylistStatus::Failed,
                },
                refresh: match r.refresh {
                    tolocha_core::model::RefreshPolicy::OnStartup => RefreshKind::OnStartup,
                    tolocha_core::model::RefreshPolicy::Daily => RefreshKind::Daily,
                    tolocha_core::model::RefreshPolicy::Never => RefreshKind::Never,
                },
                ago: i32::try_from(ago).unwrap_or(i32::MAX),
                ago_unit: unit,
                guide: guide_kind(r.guide),
                guide_http_status: match r.guide {
                    GuideStatus::Failed(GuideError::HttpStatus(code)) => i32::from(code),
                    _ => 0,
                },
            }
        })
        .collect();
    bridge.set_rows(ModelRc::new(VecModel::from(rows)));
    let (add, row, action) = match view.focused() {
        PlaylistsFocus::Add => (true, -1, -1),
        PlaylistsFocus::Row { row, action } => (
            false,
            i32::try_from(row).unwrap_or(0),
            action.and_then(|a| i32::try_from(a).ok()).unwrap_or(-1),
        ),
    };
    bridge.set_add_focused(add);
    bridge.set_focused_row(row);
    bridge.set_focused_action(action);
}

/// Shows the settings.
pub fn settings(app: &AppWindow, view: &SettingsView, playlist_name: &str) {
    use crate::controllers::settings::SettingsItem;
    use tolocha_core::model::{Language, StartupChannel};

    let bridge = app.global::<SettingsBridge>();
    bridge.set_english(view.language() == Language::En);
    bridge.set_start_last_watched(view.startup() == StartupChannel::LastWatched);
    bridge.set_playlist_name(playlist_name.into());
    bridge.set_update_check(view.update_check());
    bridge.set_has_guide_row(view.guide().is_some());
    bridge.set_guide_on(view.guide() == Some(true));
    let groups: Vec<SettingsGroup> = view
        .groups()
        .iter()
        .map(|g| SettingsGroup {
            name: g.name.as_str().into(),
            hidden: g.hidden,
        })
        .collect();
    bridge.set_groups(ModelRc::new(VecModel::from(groups)));
    let (focused, group) = match view.focused() {
        SettingsItem::Language => (SettingsFocusKind::Language, 0),
        SettingsItem::Startup => (SettingsFocusKind::Startup, 0),
        SettingsItem::UpdateCheck => (SettingsFocusKind::UpdateCheck, 0),
        SettingsItem::Guide => (SettingsFocusKind::Guide, 0),
        SettingsItem::About => (SettingsFocusKind::About, 0),
        SettingsItem::Sharing => (SettingsFocusKind::Sharing, 0),
        SettingsItem::Backup => (SettingsFocusKind::Backup, 0),
        SettingsItem::Group(i) => (SettingsFocusKind::Group, i),
    };
    bridge.set_focused(focused);
    bridge.set_focused_group(i32::try_from(group).unwrap_or(0));
}

/// What the player overlay says about the channel being played.
#[derive(Debug, Clone, Default)]
pub struct NowPlaying {
    pub name: String,
    pub group: String,
    /// data-model.md Channel.number.
    pub number: Option<u32>,
    pub favorite: bool,
    pub programme: PanelProgramme,
}

/// What the guide says of the channel on screen, already written for reading (FR-010).
#[derive(Debug, Clone, Default)]
pub struct PanelProgramme {
    /// "21:00 – 22:00  Title"; empty without a programme.
    pub now: String,
    pub percent: u8,
    /// "22:00  Title".
    pub next: String,
}

/// A time of a video: `4:05`, or `1:02:03` from one hour on.
pub fn clock_time(ms: i64) -> String {
    let seconds = ms.max(0) / 1000;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The position bar of a video.
fn video_bar(bridge: &PlayerBridge<'_>, player: &Player) {
    let video = player.video();
    bridge.set_video(video.is_some());
    bridge.set_bar_focused(player.layer() == Layer::Bar);
    let Some(video) = video else {
        return;
    };
    #[allow(clippy::cast_precision_loss)]
    let fraction = |ms: i64| {
        if video.duration_ms > 0 {
            (ms as f64 / video.duration_ms as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    };
    bridge.set_elapsed(clock_time(video.shown_ms).into());
    bridge.set_duration(clock_time(video.duration_ms).into());
    bridge.set_duration_ms(i32::try_from(video.duration_ms).unwrap_or(i32::MAX));
    bridge.set_position(fraction(video.shown_ms));
    bridge.set_loaded_start(fraction(video.loaded.0));
    bridge.set_loaded_end(fraction(video.loaded.1));
}

/// Shows the player state.
pub fn player(app: &AppWindow, player: &Player, now: &NowPlaying) {
    use crate::{FailKind, PlayerStatus};
    use tolocha_core::playback::FailReason;

    let bridge = app.global::<PlayerBridge>();
    bridge.set_channel_name(now.name.as_str().into());
    bridge.set_group_name(now.group.as_str().into());
    bridge.set_number(now.number.and_then(|n| i32::try_from(n).ok()).unwrap_or(0));
    bridge.set_favorite(now.favorite);
    bridge.set_programme_now(now.programme.now.as_str().into());
    bridge.set_programme_percent(i32::from(now.programme.percent));
    bridge.set_programme_next(now.programme.next.as_str().into());
    let (status, attempt, fail, code) = match player.status() {
        Status::Loading => (PlayerStatus::Loading, 0, FailKind::Internal, 0),
        Status::Playing => (PlayerStatus::Playing, 0, FailKind::Internal, 0),
        Status::Reconnecting { attempt } => (
            PlayerStatus::Reconnecting,
            i32::from(attempt),
            FailKind::Internal,
            0,
        ),
        Status::Failed(reason) => {
            let (fail, code) = match reason {
                FailReason::Timeout => (FailKind::Timeout, 0),
                FailReason::Network => (FailKind::Network, 0),
                FailReason::Http(code) => (FailKind::Http, i32::from(code)),
                FailReason::Decode => (FailKind::Decode, 0),
                FailReason::UnsupportedFormat => (FailKind::Unsupported, 0),
                FailReason::Internal => (FailKind::Internal, 0),
                FailReason::CannotContinue => (FailKind::CannotContinue, 0),
            };
            (PlayerStatus::Failed, 0, fail, code)
        }
    };
    bridge.set_status(status);
    bridge.set_attempt(attempt);
    bridge.set_fail(fail);
    bridge.set_http_code(code);
    bridge.set_overlay(player.overlay());
    bridge.set_digits(player.digits().into());
    bridge.set_not_found(
        player
            .not_found()
            .and_then(|n| i32::try_from(n).ok())
            .unwrap_or(0),
    );
    let index = |i: Option<usize>| i.and_then(|i| i32::try_from(i).ok()).unwrap_or(-1);
    let [first, second] = player.panel_rows();
    bridge.set_first_row(panel_row(&first));
    bridge.set_second_row(panel_row(&second));
    bridge.set_focus_row(index(player.panel_focus().map(|f| f.0)));
    bridge.set_focus_column(index(player.panel_focus().map(|f| f.1)));
    bridge.set_keypad(index(player.keypad()));
    bridge.set_muted(player.muted());
    bridge.set_muted_shown(player.muted_shown());
    bridge.set_paused(player.paused());
    end_panel(&bridge, player);
    offer(&bridge, player);
    track_menu(&bridge, player);
    info(&bridge, player);
    let (notice, seconds) = match player.notice() {
        None | Some(PlayerNotice::Muted) => (crate::NoticeKind::None, 0),
        Some(PlayerNotice::Behind(s)) => (crate::NoticeKind::Behind, s),
        Some(PlayerNotice::Limit(s)) => (crate::NoticeKind::Limit, s),
        Some(PlayerNotice::Unavailable) => (crate::NoticeKind::Unavailable, 0),
        Some(PlayerNotice::Resumed) => (crate::NoticeKind::Resumed, 0),
        Some(PlayerNotice::CannotResume) => (crate::NoticeKind::CannotResume, 0),
        Some(PlayerNotice::ContinuesAt { position_ms }) => {
            bridge.set_notice_position(clock_time(position_ms).into());
            (crate::NoticeKind::Continues, 0)
        }
        Some(PlayerNotice::Position {
            position_ms,
            duration_ms,
        }) => {
            let text = format!("{} / {}", clock_time(position_ms), clock_time(duration_ms));
            bridge.set_notice_position(text.into());
            (crate::NoticeKind::Position, 0)
        }
    };
    bridge.set_notice(notice);
    bridge.set_notice_seconds(i32::try_from(seconds).unwrap_or(i32::MAX));
    bridge.set_side_list(player.layer() == Layer::SideList);
    video_bar(&bridge, player);
    bridge.set_error_focus(match player.error_focus() {
        Some(ErrorButton::Next) => 1,
        Some(ErrorButton::StartOver) => 2,
        _ => 0,
    });
}

/// The options of a video that ended; the name of the next one is set by the app.
fn offer(bridge: &PlayerBridge<'_>, player: &Player) {
    use crate::controllers::player::{ErrorButton, OfferButton as O};
    bridge.set_slow(player.slow());
    let buttons: Vec<crate::OfferButton> = player
        .offer()
        .into_iter()
        .map(|b| match b {
            O::StartOver => crate::OfferButton::StartOver,
            O::Back => crate::OfferButton::Back,
        })
        .collect();
    bridge.set_offer(ModelRc::new(VecModel::from(buttons)));
    bridge.set_offer_focus(
        player
            .offer_focus()
            .and_then(|i| i32::try_from(i).ok())
            .unwrap_or(-1),
    );
    bridge.set_error_start_over(player.error_buttons().contains(&ErrorButton::StartOver));
}

fn end_panel(bridge: &PlayerBridge<'_>, player: &Player) {
    use crate::controllers::player::EndOption as E;
    let options: Vec<crate::EndOption> = player
        .end_options()
        .into_iter()
        .map(|o| match o {
            E::Next => crate::EndOption::Next,
            E::Cancel => crate::EndOption::Cancel,
            E::SeeAgain => crate::EndOption::SeeAgain,
            E::Back => crate::EndOption::Back,
        })
        .collect();
    bridge.set_end_options(ModelRc::new(VecModel::from(options)));
    bridge.set_end_focus(
        player
            .end_focus()
            .and_then(|i| i32::try_from(i).ok())
            .unwrap_or(0),
    );
    bridge.set_countdown(player.countdown().map_or(-1, i32::from));
}

fn track_menu(bridge: &PlayerBridge<'_>, player: &Player) {
    let (kind, focus) = match player.layer() {
        Layer::TrackMenu {
            kind: TrackKind::Audio,
            index,
        } => (crate::TrackMenuKind::Audio, index),
        Layer::TrackMenu {
            kind: TrackKind::Subtitle,
            index,
        } => (crate::TrackMenuKind::Subtitles, index),
        _ => (crate::TrackMenuKind::None, 0),
    };
    let label = |id: i64| {
        let Layer::TrackMenu { kind, .. } = player.layer() else {
            return String::new();
        };
        player
            .tracks()
            .iter()
            .find(|t| t.kind == kind && t.id == id)
            .map(track_label)
            .unwrap_or_default()
    };
    let entries: Vec<crate::TrackEntry> = player
        .menu_entries()
        .into_iter()
        .map(|entry| match entry {
            MenuEntry::Off { selected } => crate::TrackEntry {
                label: "".into(),
                ordinal: 0,
                off: true,
                selected,
            },
            MenuEntry::Track {
                id,
                ordinal,
                selected,
            } => crate::TrackEntry {
                label: label(id).into(),
                ordinal: i32::try_from(ordinal).unwrap_or(i32::MAX),
                off: false,
                selected,
            },
        })
        .collect();
    bridge.set_menu_entries(ModelRc::new(VecModel::from(entries)));
    bridge.set_menu_focus(i32::try_from(focus).unwrap_or(0));
    bridge.set_menu_message(match player.menu_message() {
        None => crate::TrackMessage::None,
        Some(MenuMessage::NoAudio) => crate::TrackMessage::NoAudio,
        Some(MenuMessage::SingleAudio) => crate::TrackMessage::SingleAudio,
        Some(MenuMessage::NoSubtitles) => crate::TrackMessage::NoSubtitles,
        Some(MenuMessage::Unavailable) => crate::TrackMessage::Unavailable,
    });
    bridge.set_menu(kind);
}

/// The language, in its own words when it is a common one, and the title; empty when the stream
/// says neither.
pub fn track_label(track: &Track) -> String {
    let language = track.language.as_deref().map(|code| {
        match code.to_ascii_lowercase().as_str() {
            "spa" | "es" => "Español",
            "eng" | "en" => "English",
            "fra" | "fre" | "fr" => "Français",
            "deu" | "ger" | "de" => "Deutsch",
            "ita" | "it" => "Italiano",
            "por" | "pt" => "Português",
            "cat" | "ca" => "Català",
            "eus" | "baq" | "eu" => "Euskara",
            "glg" | "gl" => "Galego",
            _ => return code.to_owned(),
        }
        .to_owned()
    });
    [language, track.title.clone()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

fn info(bridge: &PlayerBridge<'_>, player: &Player) {
    use InfoField as F;
    bridge.set_info_visible(player.info_visible());
    if !player.info_visible() {
        return;
    }
    let rows: Vec<crate::InfoRow> = player
        .info_rows()
        .into_iter()
        .map(|(field, value)| crate::InfoRow {
            field: match field {
                F::Resolution => crate::InfoField::Resolution,
                F::FrameRate => crate::InfoField::FrameRate,
                F::VideoFormat => crate::InfoField::VideoFormat,
                F::Decoding => crate::InfoField::Decoding,
                F::AudioFormat => crate::InfoField::AudioFormat,
                F::AudioChannels => crate::InfoField::AudioChannels,
                F::AudioLanguage => crate::InfoField::AudioLanguage,
                F::ReceiveRate => crate::InfoField::ReceiveRate,
                F::Behind => crate::InfoField::Behind,
                F::Buffered => crate::InfoField::Buffered,
                F::Dropped => crate::InfoField::Dropped,
                F::Screen => crate::InfoField::Screen,
                F::Processor => crate::InfoField::Processor,
                F::Memory => crate::InfoField::Memory,
            },
            value: value.unwrap_or_default().into(),
        })
        .collect();
    bridge.set_info_rows(ModelRc::new(VecModel::from(rows)));
}

fn panel_row(
    buttons: &[crate::controllers::player::PanelButton],
) -> slint::ModelRc<crate::PanelButton> {
    use crate::controllers::player::PanelButton as B;
    let buttons = buttons.iter().map(|button| match button {
        B::Back => crate::PanelButton::Back,
        B::Previous => crate::PanelButton::Previous,
        B::SeekBack => crate::PanelButton::SeekBack,
        B::Pause => crate::PanelButton::Pause,
        B::SeekForward => crate::PanelButton::SeekForward,
        B::Restart => crate::PanelButton::Restart,
        B::Next => crate::PanelButton::Next,
        B::Channels => crate::PanelButton::Channels,
        B::Audio => crate::PanelButton::Audio,
        B::Subtitles => crate::PanelButton::Subtitles,
        B::Mute => crate::PanelButton::Mute,
        B::Info => crate::PanelButton::Info,
        B::Fullscreen => crate::PanelButton::Fullscreen,
        B::Favorite => crate::PanelButton::Favorite,
        B::Keypad => crate::PanelButton::Keypad,
        B::Schedule => crate::PanelButton::Schedule,
        B::Guide => crate::PanelButton::Guide,
    });
    slint::ModelRc::new(slint::VecModel::from(buttons.collect::<Vec<_>>()))
}

/// Shows the "About" page. `checked_at` is the date of the last check as the user reads it.
pub fn about(app: &AppWindow, about: &crate::controllers::about::About, checked_at: &str) {
    use crate::controllers::about::{AboutButton, AboutState, Install, InstallProblem};
    use crate::{AboutBridge, AboutButtonKind, AboutFailure, AboutInstall, AboutStatus};
    use tolocha_core::release::CheckError;

    let bridge = app.global::<AboutBridge>();
    let mut failure = AboutFailure::Offline;
    let mut install = AboutInstall::Ready;
    let (mut version, mut date, mut size, mut notes, mut done) = (
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        0.0_f32,
    );
    let status = match about.state() {
        AboutState::Idle => AboutStatus::Idle,
        AboutState::Checking => AboutStatus::Checking,
        AboutState::UpToDate => AboutStatus::UpToDate,
        AboutState::Failed(err) => {
            failure = match err {
                CheckError::Offline => AboutFailure::Offline,
                CheckError::Timeout => AboutFailure::Timeout,
                CheckError::Refused => AboutFailure::Refused,
                CheckError::BadAnswer => AboutFailure::BadAnswer,
            };
            AboutStatus::Failed
        }
        AboutState::Newer {
            release,
            install: step,
        } => {
            version = release.version.to_string();
            date = release.published_at.chars().take(10).collect();
            notes = release.notes.clone();
            let total = release.apk.as_ref().map_or(0, |a| a.size);
            if total > 0 {
                size = format!("{} MB", total.div_ceil(1_000_000));
            }
            install = match step {
                Install::Ready => AboutInstall::Ready,
                Install::NeedsPermission => AboutInstall::NeedsPermission,
                Install::Downloading { done: bytes } => {
                    done = (*bytes as f64 / total.max(1) as f64) as f32;
                    AboutInstall::Downloading
                }
                Install::Verifying => AboutInstall::Verifying,
                Install::Opened => AboutInstall::Opened,
                Install::Problem(problem) => match problem {
                    InstallProblem::NoSpace => AboutInstall::NoSpace,
                    InstallProblem::Download => AboutInstall::Download,
                    InstallProblem::Invalid => AboutInstall::Invalid,
                    InstallProblem::OtherSignature => AboutInstall::OtherSignature,
                    InstallProblem::Rejected => AboutInstall::Rejected,
                },
            };
            AboutStatus::Newer
        }
    };
    bridge.set_status(status);
    bridge.set_failure(failure);
    bridge.set_install(install);
    bridge.set_installs(about.installs());
    bridge.set_release_version(version.into());
    bridge.set_release_date(date.into());
    bridge.set_release_size(size.into());
    bridge.set_notes(notes.into());
    bridge.set_done(done);
    bridge.set_checked_at(checked_at.into());
    bridge.set_licenses_open(about.licenses_open());
    bridge.set_address(about.address_to_show().unwrap_or_default().into());
    bridge.set_focused(match about.focused() {
        AboutButton::Check => AboutButtonKind::Check,
        AboutButton::Update => AboutButtonKind::Update,
        AboutButton::Cancel => AboutButtonKind::Cancel,
        AboutButton::Project => AboutButtonKind::Project,
        AboutButton::Licenses => AboutButtonKind::Licenses,
    });
    bridge.set_scroll(i32::try_from(about.scroll()).unwrap_or(i32::MAX));
}

/// What does not change while the app runs: the version, the system and the components.
pub fn about_fixed(app: &AppWindow, system: &str) {
    use crate::controllers::about::{COMPONENTS, PROJECT_PAGE};
    use crate::{AboutBridge, AboutComponent};

    let bridge = app.global::<AboutBridge>();
    bridge.set_version(tolocha_core::release::Version::current().to_string().into());
    bridge.set_system(system.into());
    bridge.set_project(PROJECT_PAGE.into());
    let components: Vec<AboutComponent> = COMPONENTS
        .iter()
        .map(|(name, licence)| AboutComponent {
            name: (*name).into(),
            licence: (*licence).into(),
        })
        .collect();
    bridge.set_components(ModelRc::new(VecModel::from(components)));
}

/// Shows the programmes of a channel, or closes that view with `None`.
pub fn schedule(app: &AppWindow, schedule: Option<&Schedule>, language: &str) {
    use crate::{GuideBridge, GuideRow};

    let bridge = app.global::<GuideBridge>();
    let Some(schedule) = schedule else {
        bridge.set_schedule_open(false);
        return;
    };
    let clock = |at| guide_view::local_clock(at, language);
    let rows: Vec<GuideRow> = schedule
        .items()
        .iter()
        .map(|item| GuideRow {
            time: format!("{} – {}", clock(item.start), clock(item.stop)).into(),
            title: item.title.as_deref().unwrap_or_default().into(),
            current: item.current,
        })
        .collect();
    let (weekday, date) = guide_view::local_date(schedule.day(), language);
    bridge.set_channel(schedule.channel().into());
    bridge.set_day(guide_day(schedule.day_name()));
    bridge.set_weekday(i32::from(weekday));
    bridge.set_date(date.into());
    bridge.set_has_previous(schedule.has_previous_day());
    bridge.set_has_next(schedule.has_next_day());
    bridge.set_rows(ModelRc::new(VecModel::from(rows)));
    bridge.set_focused(i32::try_from(schedule.focused()).unwrap_or(0));
    bridge.set_schedule_open(true);
}

fn guide_day(name: DayName) -> crate::GuideDay {
    use crate::GuideDay;
    match name {
        DayName::Yesterday => GuideDay::Yesterday,
        DayName::Today => GuideDay::Today,
        DayName::Tomorrow => GuideDay::Tomorrow,
        DayName::Other => GuideDay::Other,
    }
}

/// Shows the data of a programme, or closes them with `None`.
pub fn card(app: &AppWindow, card: Option<&Card>, language: &str) {
    use crate::{CardBridge, CardButton as B};

    let bridge = app.global::<CardBridge>();
    let Some(card) = card else {
        bridge.set_open(false);
        return;
    };
    let buttons: Vec<B> = card
        .buttons()
        .iter()
        .map(|button| match button {
            CardButton::Watch => B::Watch,
            CardButton::Technical => B::Technical,
            CardButton::Close => B::Close,
        })
        .collect();
    // Only once: with other buttons in its place, a press on one would be lost.
    if !bridge.get_open() {
        bridge.set_buttons(ModelRc::new(VecModel::from(buttons)));
        bridge.set_detail(programme_card(card.programme(), language));
    }
    bridge.set_focused(i32::try_from(card.focused()).unwrap_or(0));
    bridge.set_scroll(card.scroll());
    bridge.set_open(true);
}

fn programme_card(p: &Programme, language: &str) -> crate::GuideProgramme {
    let clock = |at| guide_view::local_clock(at, language);
    let number = |n: Option<u32>| n.and_then(|n| i32::try_from(n).ok()).unwrap_or(0);
    let stop = p.stop.unwrap_or(p.start);
    crate::GuideProgramme {
        title: p.title.as_str().into(),
        subtitle: p.subtitle.as_deref().unwrap_or_default().into(),
        time: format!("{} – {}", clock(p.start), clock(stop)).into(),
        minutes: i32::try_from((stop - p.start) / 60).unwrap_or(0),
        category: p.category.as_deref().unwrap_or_default().into(),
        season: number(p.season),
        episode: number(p.episode),
        description: p.description.as_deref().unwrap_or_default().into(),
    }
}

/// Shows the programme grid, or closes it with `None`. `folder` is its group.
pub fn grid(
    app: &AppWindow,
    grid: Option<(&Grid, GroupRef)>,
    snapshot: &tolocha_core::snapshot::PlaylistSnapshot,
    language: &str,
) {
    use crate::{GridBridge, GridCell, GridRow};

    let bridge = app.global::<GridBridge>();
    let Some((grid, folder)) = grid else {
        bridge.set_open(false);
        return;
    };
    let clock = |at| guide_view::local_clock(at, language);
    let (kind, name) = match folder {
        GroupRef::Favorites => (GroupKind::Favorites, ""),
        GroupRef::Recent => (GroupKind::Recent, ""),
        GroupRef::Playlist(g) => (
            GroupKind::Playlist,
            snapshot
                .groups
                .get(g)
                .map_or("", |g| if g.is_ungrouped() { "" } else { &g.name }),
        ),
    };
    bridge.set_folder_kind(kind);
    bridge.set_folder(name.into());
    bridge.set_has_previous(grid.has_previous_folder());
    bridge.set_has_next(grid.has_next_folder());
    bridge.set_header_focused(grid.header_focused());

    let start = grid.start();
    let (weekday, date) = guide_view::local_date(start, language);
    let today = guide_view::local_date(grid.now(), language).1;
    let day = if date == today {
        DayName::Today
    } else if date == guide_view::local_date(grid.now() + 86_400, language).1 {
        DayName::Tomorrow
    } else if date == guide_view::local_date(grid.now() - 86_400, language).1 {
        DayName::Yesterday
    } else {
        DayName::Other
    };
    bridge.set_day(guide_day(day));
    bridge.set_weekday(i32::from(weekday));
    bridge.set_date(date.into());

    let focused = grid.focused_cell();
    bridge.set_focused_time(
        focused
            .as_ref()
            .map_or_else(String::new, |c| {
                format!("{} – {}", clock(c.start), clock(c.stop))
            })
            .into(),
    );
    bridge.set_focused_title(focused.and_then(|c| c.title).unwrap_or_default().into());
    let hours: Vec<slint::SharedString> = (0..SPAN / 1800)
        .map(|i| clock(start + i * 1800).into())
        .collect();
    bridge.set_hours(ModelRc::new(VecModel::from(hours)));
    bridge.set_now_x((grid.now() - start) as f32 / SPAN as f32);

    let rows: Vec<GridRow> = grid
        .visible()
        .into_iter()
        .map(|row| {
            let cells: Vec<GridCell> = row
                .cells
                .into_iter()
                .map(|c| GridCell {
                    x: c.x,
                    width: c.width,
                    title: c.title.unwrap_or_default().into(),
                    on_air: c.on_air,
                    focused: c.focused,
                })
                .collect();
            GridRow {
                number: i32::try_from(row.number).unwrap_or(0),
                name: row.name.into(),
                cells: ModelRc::new(VecModel::from(cells)),
            }
        })
        .collect();
    bridge.set_rows(ModelRc::new(VecModel::from(rows)));
    bridge.set_open(true);
}

/// Shows the "Backup" page.
pub fn backup(app: &AppWindow, view: &BackupView) {
    use crate::{BackupBridge, BackupFocusKind as F, BackupMessage as M, BackupPageKind as P};

    let bridge = app.global::<BackupBridge>();
    bridge.set_page(match view.page() {
        BackupPage::Home => P::Home,
        BackupPage::Export => P::Export,
        BackupPage::Password => P::Password,
        BackupPage::Summary => P::Summary,
        BackupPage::Confirm => P::Confirm,
    });
    bridge.set_focused(match view.focused() {
        BackupFocus::Export => F::Export,
        BackupFocus::Import => F::Import,
        BackupFocus::Password => F::Password,
        BackupFocus::Again => F::Again,
        BackupFocus::Show => F::Show,
        BackupFocus::Accept => F::Accept,
        BackupFocus::Combine => F::Combine,
        BackupFocus::Replace => F::Replace,
        BackupFocus::Cancel => F::Cancel,
        BackupFocus::Back => F::Back,
    });
    bridge.set_message(match (view.error(), view.outcome()) {
        (Some(error), _) => match error {
            BackupError::WeakPassword => M::WeakPassword,
            BackupError::Mismatch => M::Mismatch,
            BackupError::NotABackup => M::NotABackup,
            BackupError::NewerFormat => M::NewerFormat,
            BackupError::WrongPassword => M::WrongPassword,
            BackupError::TooLarge => M::TooLarge,
            BackupError::NoPicker => M::NoPicker,
            BackupError::Failed => M::Failed,
        },
        (None, Some(Outcome::Saved { .. })) => M::Saved,
        (None, Some(Outcome::Imported)) => M::Imported,
        (None, None) => M::None,
    });
    bridge.set_grouped(view.grouped());
    bridge.set_working(view.working());
    bridge.set_show_password(view.shows_password());
    bridge.set_password(view.password().into());
    bridge.set_again(view.again().into());
    let mut without = match view.outcome() {
        Some(Outcome::Saved { without_content }) => without_content.join(", "),
        _ => String::new(),
    };
    if let Some(summary) = view.summary() {
        bridge.set_device_name(summary.device_name.as_str().into());
        bridge.set_date(summary.date.as_str().into());
        let lists: Vec<slint::SharedString> =
            summary.lists.iter().map(|l| l.as_str().into()).collect();
        bridge.set_lists(ModelRc::new(VecModel::from(lists)));
        without = summary.without_content.join(", ");
    }
    bridge.set_without_content(without.into());
}

/// Shows the "Sharing" page.
pub fn sharing(app: &AppWindow, view: &SharingView) {
    use crate::{
        SharingBridge, SharingDevice, SharingFocusKind as F, SharingMessage as M,
        SharingPageKind as P,
    };

    let bridge = app.global::<SharingBridge>();
    bridge.set_page(match view.page() {
        SharingPage::Off => P::Off,
        SharingPage::Consent(_) => P::Consent,
        SharingPage::ShowCode => P::ShowCode,
        SharingPage::Search => P::Search,
        SharingPage::EnterCode => P::EnterCode,
        SharingPage::Joining => P::Joining,
        SharingPage::Group => P::Group,
        SharingPage::Rename => P::Rename,
        SharingPage::ConfirmRemove(_) => P::ConfirmRemove,
        SharingPage::ConfirmLeave => P::ConfirmLeave,
    });
    let (focused, index) = match view.focused() {
        SharingFocus::Show => (F::Show, 0),
        SharingFocus::Enter => (F::Enter, 0),
        SharingFocus::Back => (F::Back, 0),
        SharingFocus::Accept => (F::Accept, 0),
        SharingFocus::Cancel => (F::Cancel, 0),
        SharingFocus::Found(i) => (F::Found, i),
        SharingFocus::Key(i) => (F::Key, i),
        SharingFocus::Remove(i) => (F::Remove, i),
        SharingFocus::Add => (F::Add, 0),
        SharingFocus::SyncNow => (F::SyncNow, 0),
        SharingFocus::Rename => (F::Rename, 0),
        SharingFocus::Leave => (F::Leave, 0),
        SharingFocus::Name => (F::Name, 0),
        SharingFocus::Save => (F::Save, 0),
    };
    bridge.set_focused(focused);
    bridge.set_focused_index(i32::try_from(index).unwrap_or(0));
    let group = view.group();
    bridge.set_message(match group.problem {
        None => M::None,
        Some(SharingProblem::Incompatible) => M::Incompatible,
        Some(SharingProblem::Removed) => M::Removed,
        Some(SharingProblem::Network) => M::Network,
        Some(SharingProblem::WrongCode) => M::WrongCode,
        Some(SharingProblem::CodeExpired) => M::CodeExpired,
        Some(SharingProblem::Failed) => M::Failed,
    });
    let devices: Vec<SharingDevice> = group
        .devices
        .iter()
        .map(|d| SharingDevice {
            name: d.name.as_str().into(),
            connected: d.connected,
            last_contact: d.last_contact.as_str().into(),
        })
        .collect();
    bridge.set_devices(ModelRc::new(VecModel::from(devices)));
    let found: Vec<slint::SharedString> = view.found().iter().map(|n| n.as_str().into()).collect();
    bridge.set_found(ModelRc::new(VecModel::from(found)));
    bridge.set_nobody_found(view.nobody_found());
    bridge.set_pending(group.pending);
    bridge.set_own_name(view.name().into());
    bridge.set_code(view.code().into());
    bridge.set_typed(view.typed().into());
    bridge.set_new_name(view.new_name().into());
    if let SharingPage::ConfirmRemove(i) = view.page() {
        let name = group.devices.get(*i).map_or("", |d| d.name.as_str());
        bridge.set_subject(name.into());
    }
}
