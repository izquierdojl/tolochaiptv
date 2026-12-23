//! Specification 005, block C: the "About" page (data-model.md states,
//! contracts/input-actions.md "Acerca de").
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tolocha_core::model::Timestamp;
use tolocha_core::ports::{InstallOutcome, InstallSupport, Links, UpdateInstaller};
use tolocha_core::release::{Apk, CheckError, CheckResult, DownloadError, Release};
use tolocha_core::testing::{FakeInstaller, FakeLinks};
use tolocha_ui::controllers::about::{
    About, AboutButton as B, AboutEffect as E, AboutState, Install, InstallProblem, should_notify,
};
use tolocha_ui::input::{Action, Direction};

const PAGE: &str = "https://github.com/izquierdojl/tolochaiptv/releases/tag/v9.0.0";

fn release(apk: bool) -> Release {
    Release {
        version: "9.0.0".parse().unwrap(),
        published_at: "2026-12-30T10:00:00Z".into(),
        page_url: PAGE.into(),
        notes: "• Algo".into(),
        apk: apk.then(|| Apk {
            url: format!("{PAGE}/a.apk"),
            size: 100,
            sha256: None,
        }),
    }
}

fn about(installer: &Arc<FakeInstaller>) -> About {
    About::new(
        Arc::clone(installer) as Arc<dyn UpdateInstaller>,
        PathBuf::from("/cache/updates/update.apk"),
        None,
    )
}

fn checked(about: &mut About, result: CheckResult) {
    assert_eq!(about.activate(B::Check), E::Check);
    assert_eq!(*about.state(), AboutState::Checking);
    assert_eq!(about.activate(B::Check), E::None, "one check at a time");
    about.checked(result, Timestamp::from_millis(5));
}

fn newer(installer: &Arc<FakeInstaller>, apk: bool) -> About {
    let mut about = about(installer);
    checked(&mut about, CheckResult::Newer(release(apk)));
    about
}

fn install(about: &About) -> Install {
    match about.state() {
        AboutState::Newer { install, .. } => *install,
        other => panic!("no new version: {other:?}"),
    }
}

fn move_focus(d: Direction) -> Action {
    Action::MoveFocus(d)
}

#[test]
fn the_three_results_of_a_check_and_its_date() {
    let installer = Arc::new(FakeInstaller::new(InstallSupport::Link));
    let mut about = about(&installer);
    assert_eq!(*about.state(), AboutState::Idle);
    assert_eq!(about.checked_at(), None);
    checked(&mut about, CheckResult::UpToDate);
    assert_eq!(*about.state(), AboutState::UpToDate);
    assert_eq!(about.checked_at(), Some(Timestamp::from_millis(5)));
    checked(&mut about, CheckResult::Failed(CheckError::Offline));
    assert_eq!(*about.state(), AboutState::Failed(CheckError::Offline));
    checked(&mut about, CheckResult::Newer(release(true)));
    assert_eq!(install(&about), Install::Ready);
}

#[test]
fn keys_move_between_the_buttons_scroll_the_notes_and_go_back() {
    let installer = Arc::new(FakeInstaller::new(InstallSupport::Link));
    let mut about = newer(&installer, true);
    assert_eq!(
        about.buttons(),
        [B::Check, B::Update, B::Project, B::Licenses]
    );
    assert_eq!(about.focused(), B::Check);
    assert_eq!(about.apply(move_focus(Direction::Left)), E::None);
    about.apply(move_focus(Direction::Right));
    assert_eq!(about.focused(), B::Update);
    assert_eq!(about.apply(Action::Activate), E::OpenLink(PAGE.into()));
    assert_eq!(
        about.apply(move_focus(Direction::Up)),
        E::None,
        "at the top"
    );
    assert_eq!(about.apply(move_focus(Direction::Down)), E::Changed);
    assert_eq!(about.scroll(), 1);
    about.apply(move_focus(Direction::Up));
    assert_eq!(about.scroll(), 0);
    assert_eq!(about.apply(Action::Back), E::Close);
    // The list of components is closed before the page.
    assert_eq!(about.activate(B::Licenses), E::Changed);
    assert!(about.licenses_open());
    assert_eq!(about.apply(Action::Back), E::Changed);
    assert!(!about.licenses_open());
}

#[test]
fn the_desktop_offers_the_page_and_android_the_update() {
    let desktop = Arc::new(FakeInstaller::new(InstallSupport::Link));
    let mut about = newer(&desktop, true);
    assert!(!about.installs());
    assert_eq!(about.activate(B::Update), E::OpenLink(PAGE.into()));

    let android = Arc::new(FakeInstaller::new(InstallSupport::Install));
    let mut about = newer(&android, true);
    assert!(about.installs());
    assert!(matches!(about.activate(B::Update), E::Download(apk) if apk.size == 100));

    // A release without package only has its page.
    let mut about = newer(&android, false);
    assert!(!about.installs());
    assert_eq!(about.activate(B::Update), E::OpenLink(PAGE.into()));
}

#[test]
fn without_permission_it_is_asked_for_first() {
    let android = Arc::new(FakeInstaller::new(InstallSupport::Install));
    android.allowed.store(false, Ordering::SeqCst);
    let mut about = newer(&android, true);
    assert_eq!(about.activate(B::Update), E::Changed);
    assert_eq!(install(&about), Install::NeedsPermission);
    assert_eq!(about.activate(B::Update), E::OpenPermission);
    assert_eq!(install(&about), Install::Ready);
    android.allowed.store(true, Ordering::SeqCst);
    assert!(matches!(about.activate(B::Update), E::Download(_)));
}

#[test]
fn twice_the_size_of_the_package_must_be_free() {
    let android = Arc::new(FakeInstaller::new(InstallSupport::Install));
    *android.free.lock().unwrap() = Some(199);
    let mut about = newer(&android, true);
    assert_eq!(about.activate(B::Update), E::Changed);
    assert_eq!(install(&about), Install::Problem(InstallProblem::NoSpace));
    *android.free.lock().unwrap() = Some(200);
    assert!(matches!(about.activate(B::Update), E::Download(_)));
}

#[test]
fn progress_cancel_and_failures() {
    let android = Arc::new(FakeInstaller::new(InstallSupport::Install));
    let mut about = newer(&android, true);
    about.activate(B::Update);
    assert_eq!(install(&about), Install::Downloading { done: 0 });
    assert_eq!(about.buttons(), [B::Cancel, B::Project, B::Licenses]);
    assert_eq!(about.focused(), B::Cancel);
    about.progress(40);
    assert_eq!(install(&about), Install::Downloading { done: 40 });
    assert_eq!(about.activate(B::Cancel), E::Cancel);
    about.downloaded(Err(DownloadError::Cancelled));
    assert_eq!(install(&about), Install::Ready);

    about.activate(B::Update);
    about.downloaded(Err(DownloadError::Network));
    assert_eq!(install(&about), Install::Problem(InstallProblem::Download));
    about.activate(B::Update);
    about.downloaded(Err(DownloadError::Disk));
    assert_eq!(install(&about), Install::Problem(InstallProblem::NoSpace));

    for (outcome, state) in [
        (
            InstallOutcome::Invalid,
            Install::Problem(InstallProblem::Invalid),
        ),
        (
            InstallOutcome::OtherSignature,
            Install::Problem(InstallProblem::OtherSignature),
        ),
        (
            InstallOutcome::Rejected,
            Install::Problem(InstallProblem::Rejected),
        ),
        (InstallOutcome::Opened, Install::Opened),
    ] {
        about.activate(B::Update);
        about.downloaded(Ok(()));
        assert_eq!(install(&about), Install::Verifying);
        about.installed(outcome);
        assert_eq!(install(&about), state);
    }
}

#[test]
fn without_a_browser_the_address_is_shown() {
    let links = FakeLinks::default();
    let installer = Arc::new(FakeInstaller::new(InstallSupport::Link));
    let mut about = newer(&installer, false);
    about.open_link(&links, PAGE);
    assert_eq!(about.address_to_show(), None);
    assert_eq!(*links.opened.lock().unwrap(), [PAGE]);
    links.broken.store(true, Ordering::SeqCst);
    about.open_link(&links, PAGE);
    assert_eq!(about.address_to_show(), Some(PAGE));
    let _: &dyn Links = &links;
    let _: (AtomicBool, Mutex<()>) = Default::default();
}

#[test]
fn a_version_is_announced_once() {
    let newer = CheckResult::Newer(release(true));
    let version = release(true).version;
    assert_eq!(should_notify(&newer, true, None), Some(version));
    assert_eq!(should_notify(&newer, true, Some(version)), None);
    assert_eq!(
        should_notify(&newer, true, Some("8.0.0".parse().unwrap())),
        Some(version)
    );
    assert_eq!(should_notify(&newer, false, None), None);
    assert_eq!(should_notify(&CheckResult::UpToDate, true, None), None);
}
