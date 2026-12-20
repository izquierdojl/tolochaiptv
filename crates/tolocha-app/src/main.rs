//! TolochaIPTV application: platform entry points and dependency wiring.
#![forbid(unsafe_code)]

mod app;
mod diagnostics;
mod logging;
mod platform;
mod search_worker;
mod workers;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use tolocha_core::library::Library;
use tolocha_core::ports::{Store, SystemLocale};

const USAGE: &str = "Usage: tolochaiptv [--data-dir DIR] [--verbose]";

#[derive(Debug, Default)]
struct Args {
    data_dir: Option<PathBuf>,
    verbose: bool,
    snapshot: Option<PathBuf>,
    open_form: bool,
    search: Option<String>,
    screen: Option<String>,
}

fn parse_args(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<Args, String> {
    let mut parsed = Args::default();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--data-dir") => {
                parsed.data_dir = Some(args.next().ok_or("--data-dir needs a directory")?.into());
            }
            Some("--verbose") => parsed.verbose = true,
            Some("--snapshot") if cfg!(debug_assertions) => {
                parsed.snapshot = Some(args.next().ok_or("--snapshot needs a file")?.into());
            }
            Some("--open-form") if cfg!(debug_assertions) => parsed.open_form = true,
            Some("--search") if cfg!(debug_assertions) => {
                let query = args.next().ok_or("--search needs a query")?;
                parsed.search = Some(query.to_string_lossy().into_owned());
            }
            Some("--screen") if cfg!(debug_assertions) => {
                let screen = args.next().ok_or("--screen needs playlists or settings")?;
                parsed.screen = Some(screen.to_string_lossy().into_owned());
            }
            Some("--help" | "-h") => return Err(USAGE.to_owned()),
            _ => return Err(format!("unknown argument {arg:?}\n{USAGE}")),
        }
    }
    Ok(parsed)
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let dirs = platform::Dirs::resolve(args.data_dir.clone());
    let level = if args.verbose {
        log::LevelFilter::Debug
    } else {
        log::LevelFilter::Info
    };
    logging::init(Some(&dirs.cache), level);
    match start(&dirs, args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            log::error!("{err}");
            ExitCode::FAILURE
        }
    }
}

fn start(dirs: &platform::Dirs, args: Args) -> Result<(), String> {
    std::fs::create_dir_all(&dirs.data).map_err(|e| format!("data directory: {e}"))?;
    let locale = platform::DesktopLocale.locale();
    let store = tolocha_store::store::SqliteStore::open(&dirs.data, locale.as_deref())
        .map_err(|e| format!("could not open the database: {e}"))?;
    let store: Arc<dyn Store> = Arc::new(store);
    let secrets = tolocha_store::secrets::open_secret_store(&dirs.data, platform::keyring_store());
    let library = Library::new(
        Arc::clone(&store),
        secrets,
        Arc::new(tolocha_net::UreqFetcher::for_playlists()),
        Arc::new(app::SystemClock),
    );
    let settings = store
        .settings()
        .map_err(|e| format!("could not read settings: {e}"))?;
    let services = app::Services {
        store,
        library: Arc::new(library),
        picker: Arc::new(platform::file_picker_desktop::DesktopFilePicker),
        workers: workers::Workers::new(2),
        search: std::sync::Arc::new(search_worker::SearchWorker::new()),
    };
    app::run(
        services,
        settings,
        app::Options {
            snapshot: args.snapshot,
            open_form: args.open_form,
            search: args.search,
            screen: args.screen,
        },
    )
}
