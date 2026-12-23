#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Mutex;

use tolocha_core::library::AddError;
use tolocha_core::model::{CertificateProblem, LoadError, PlaylistSource};
use tolocha_ui::controllers::playlist_form::{FormError, FormState, PlaylistForm, SourceKind};
use tolocha_ui::file_picker::{FilePicker, PickedFile};

/// Returns the queued answers in order; `None` means the user cancelled.
struct FakeFilePicker(Mutex<Vec<Option<PickedFile>>>);

impl FakeFilePicker {
    fn answering(answers: Vec<Option<PickedFile>>) -> Self {
        Self(Mutex::new(answers.into_iter().rev().collect()))
    }
}

impl FilePicker for FakeFilePicker {
    fn pick_playlist(&self) -> Option<PickedFile> {
        self.0.lock().unwrap().pop().flatten()
    }
}

fn filled_form() -> PlaylistForm {
    let mut form = PlaylistForm::new(["Casa".to_owned()]);
    form.set_url("https://user:secret@example.com/list.m3u?token=abc");
    form.set_name("Mi lista");
    form.set_user_agent("VLC/3.0");
    form.set_referrer("https://example.com/");
    form
}

#[test]
fn cancelling_the_picker_keeps_the_form_intact() {
    let mut form = filled_form();
    let picker = FakeFilePicker::answering(vec![None]);
    assert!(!form.pick_file(&picker));
    assert_eq!(form.kind(), SourceKind::Url);
    assert_eq!(
        form.url(),
        "https://user:secret@example.com/list.m3u?token=abc"
    );
    assert_eq!(form.name(), "Mi lista");
    assert_eq!(form.user_agent(), "VLC/3.0");
    assert!(form.picked().is_none());
}

#[test]
fn desktop_pick_fills_a_file_source() {
    let mut form = PlaylistForm::new([]);
    let path = PathBuf::from("/home/u/listas/deportes.m3u8");
    let picker = FakeFilePicker::answering(vec![Some(PickedFile::Path(path.clone()))]);
    assert!(form.pick_file(&picker));
    assert_eq!(form.kind(), SourceKind::File);
    assert_eq!(form.source().unwrap(), PlaylistSource::File { path });
    assert_eq!(form.source_display(), "deportes.m3u8");
    assert_eq!(form.proposed_name().as_deref(), Some("deportes"));
    let new = form.submit().unwrap();
    assert!(new.name.is_none());
    assert!(form.is_loading());
}

#[test]
fn android_import_fills_an_imported_file_source() {
    let mut form = PlaylistForm::new([]);
    let stored = PathBuf::from("/data/files/imports/7.m3u");
    let picker = FakeFilePicker::answering(vec![Some(PickedFile::Imported {
        original_name: "tdt.m3u".into(),
        stored: stored.clone(),
    })]);
    assert!(form.pick_file(&picker));
    assert_eq!(
        form.source().unwrap(),
        PlaylistSource::ImportedFile {
            original_name: "tdt.m3u".into(),
            stored
        }
    );
    assert_eq!(form.source_display(), "tdt.m3u");
}

#[test]
fn load_errors_preserve_the_typed_input() {
    let mut form = filled_form();
    form.submit().unwrap();
    form.progress(4096);
    assert_eq!(form.state(), FormState::Loading { bytes: 4096 });
    form.failed(&AddError::Load(LoadError::Unreachable));
    assert_eq!(form.state(), FormState::Editing);
    assert_eq!(form.error(), Some(FormError::Unreachable));
    assert_eq!(
        form.url(),
        "https://user:secret@example.com/list.m3u?token=abc"
    );
    assert_eq!(form.name(), "Mi lista");
    assert_eq!(form.referrer(), "https://example.com/");

    form.submit().unwrap();
    form.failed(&AddError::Load(LoadError::NotM3u {
        looks_like_stream: true,
    }));
    assert_eq!(form.error(), Some(FormError::LooksLikeStream));
}

#[test]
fn cancelled_load_returns_to_editing_without_error() {
    let mut form = filled_form();
    form.submit().unwrap();
    form.failed(&AddError::Load(LoadError::Cancelled));
    assert_eq!(form.state(), FormState::Editing);
    assert_eq!(form.error(), None);
    assert_eq!(form.name(), "Mi lista");
}

#[test]
fn invalid_input_is_reported_inline() {
    let mut form = PlaylistForm::new(["Casa".to_owned()]);
    assert_eq!(form.submit().unwrap_err(), FormError::MissingUrl);
    form.set_url("ftp://example.com/x.m3u");
    assert_eq!(form.submit().unwrap_err(), FormError::InvalidUrl);
    form.set_url("https://");
    assert_eq!(form.submit().unwrap_err(), FormError::InvalidUrl);
    form.set_url("https://example.com/x.m3u");
    form.set_name("CASA");
    assert_eq!(form.submit().unwrap_err(), FormError::DuplicateName);
    form.set_name("x".repeat(81));
    assert_eq!(form.submit().unwrap_err(), FormError::NameTooLong);
    form.set_kind(SourceKind::File);
    assert_eq!(form.submit().unwrap_err(), FormError::MissingFile);
    assert!(!form.is_loading());
}

#[test]
fn the_form_shows_only_redacted_urls() {
    let form = filled_form();
    let shown = form.source_display();
    assert!(!shown.contains("secret"), "{shown}");
    assert!(!shown.contains("abc"), "{shown}");
    assert!(shown.contains("example.com"));
}

#[test]
fn submission_trims_and_drops_empty_headers() {
    let mut form = PlaylistForm::new([]);
    form.set_url("  https://example.com/a.m3u  ");
    form.set_user_agent("   ");
    form.set_referrer(" https://r.example/ ");
    let new = form.submit().unwrap();
    assert!(new.user_agent.is_none());
    assert_eq!(new.referrer.as_deref(), Some("https://r.example/"));
    assert_eq!(form.proposed_name().as_deref(), Some("example.com"));
}

#[test]
fn fields_are_frozen_while_loading() {
    let mut form = filled_form();
    form.submit().unwrap();
    form.set_url("https://other.example/");
    form.set_name("Otra");
    assert_eq!(form.name(), "Mi lista");
    form.cancelled();
    assert_eq!(form.state(), FormState::Editing);
}

mod navigation {
    use tolocha_ui::controllers::playlist_form::{Field, FormEffect, PlaylistForm, SourceKind};
    use tolocha_ui::input::{Action, Direction};

    fn mv(dir: Direction) -> Action {
        Action::MoveFocus(dir)
    }

    #[test]
    fn dpad_walks_every_field() {
        let mut form = PlaylistForm::new([]);
        assert_eq!(form.focused(), Field::Source);
        assert!(form.text_focused());
        form.apply(mv(Direction::Up));
        assert_eq!(form.focused(), Field::Kind);
        assert!(!form.text_focused());
        assert_eq!(form.apply(mv(Direction::Right)), FormEffect::Changed);
        assert_eq!(form.kind(), SourceKind::File);
        form.apply(mv(Direction::Down));
        assert_eq!(form.apply(Action::Activate), FormEffect::PickFile);
        for expected in [
            Field::Name,
            Field::UserAgent,
            Field::Referrer,
            Field::Guide,
            Field::Save,
        ] {
            form.apply(mv(Direction::Down));
            assert_eq!(form.focused(), expected);
        }
        form.apply(mv(Direction::Left));
        assert_eq!(form.focused(), Field::Cancel);
        assert_eq!(form.apply(Action::Activate), FormEffect::Close);
    }

    #[test]
    fn enter_on_the_last_field_submits_and_back_cancels_the_load() {
        let mut form = PlaylistForm::new([]);
        form.set_url("https://example.com/a.m3u");
        form.focus(Field::Referrer);
        assert_eq!(form.apply(Action::Activate), FormEffect::Submit);
        form.submit().unwrap();
        assert!(!form.text_focused());
        assert_eq!(form.apply(Action::Back), FormEffect::CancelLoad);
        assert_eq!(form.apply(mv(Direction::Down)), FormEffect::None);
    }
}

/// T025, FR-010: a refused certificate has its own error (not "could not be reached"), the
/// form stays editable with what was typed, and nothing offers to go on.
#[test]
fn a_refused_certificate_is_its_own_error_and_keeps_the_input() {
    for problem in [
        CertificateProblem::Expired,
        CertificateProblem::UnknownIssuer,
        CertificateProblem::NameMismatch,
        CertificateProblem::Other,
    ] {
        let mut form = filled_form();
        form.submit().unwrap();
        form.failed(&AddError::Load(LoadError::Certificate(problem)));
        assert_eq!(form.error(), Some(FormError::Certificate(problem)));
        assert_ne!(form.error(), Some(FormError::Unreachable));
        assert_eq!(form.state(), FormState::Editing);
        assert_eq!(
            form.url(),
            "https://user:secret@example.com/list.m3u?token=abc"
        );
    }
}
