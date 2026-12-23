//! Copies controller state into the Slint globals. The views hold no state of their own.

use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, VecModel};
use tolocha_core::model::CertificateProblem;

use tolocha_core::tracks::{Track, TrackKind};

use crate::PlayerBridge;
use crate::controllers::browse::{Browse, Column, GroupRef};
use crate::controllers::confirm::{Confirm, ConfirmKind};
use crate::controllers::context_menu::{ContextMenu, MenuItem};
use crate::controllers::notifications::Notice;
use crate::controllers::player::{
    ErrorButton, InfoField, Layer, MenuEntry, MenuMessage, Player, PlayerNotice, Status,
};
use crate::controllers::playlist_form::{Field, FormError, FormState, PlaylistForm, SourceKind};
use crate::controllers::playlists::{PlaylistsFocus, PlaylistsView, RowStatus};
use crate::controllers::search::{SearchFocus, SearchView};
use crate::controllers::settings::SettingsView;
use crate::models::{ChannelsModel, GroupsModel, ResultsModel};
use crate::{
    AgoUnit, AppState, AppWindow, BrowseBridge, BrowseColumn, DialogKind, FormBridge,
    FormErrorKind, FormField, GroupKind, MenuBridge, MenuItemKind, PlaylistItem, PlaylistStatus,
    PlaylistsBridge, RefreshKind, SearchBridge, SearchFocusKind, SettingsBridge, SettingsGroup,
    ToastKind,
};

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
    }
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
    let groups: Vec<SettingsGroup> = view
        .groups()
        .iter()
        .map(|g| SettingsGroup {
            name: g.name.as_str().into(),
            hidden: g.hidden,
        })
        .collect();
    bridge.set_groups(ModelRc::new(VecModel::from(groups)));
    bridge.set_focused(match view.focused() {
        SettingsItem::Language => 0,
        SettingsItem::Startup => 1,
        SettingsItem::Group(i) => i32::try_from(i + 2).unwrap_or(0),
    });
}

/// What the player overlay says about the channel being played.
#[derive(Debug, Clone, Default)]
pub struct NowPlaying {
    pub name: String,
    pub group: String,
    /// data-model.md Channel.number.
    pub number: Option<u32>,
    pub favorite: bool,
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
        _ => 0,
    });
}

/// The options of a video that ended; the name of the next one is set by the app.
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
    });
    slint::ModelRc::new(slint::VecModel::from(buttons.collect::<Vec<_>>()))
}
