//! TolochaIPTV application: platform entry points and dependency wiring.
// Only the exported Android entry point needs `unsafe`.
#![deny(unsafe_code)]

mod app;
mod diagnostics;
mod logging;
mod logos;
mod platform;
mod search_worker;
mod workers;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use tolocha_core::library::Library;
use tolocha_core::ports::{Store, SystemLocale};

const USAGE: &str = "Usage: tolochaiptv [--data-dir DIR] [--verbose] [--add URL] [--fps]
       [--bench-startup] [--bench-zap [CHANNEL]]";

#[derive(Debug, Default)]
struct Args {
    data_dir: Option<PathBuf>,
    verbose: bool,
    snapshot: Option<PathBuf>,
    open_form: bool,
    search: Option<String>,
    screen: Option<String>,
    add: Option<String>,
    play: Option<u32>,
    bench_zap: Option<u32>,
    bench_startup: bool,
    fps: bool,
}

fn parse_args(args: impl Iterator<Item = std::ffi::OsString>) -> Result<Args, String> {
    let mut args = args.peekable();
    let mut parsed = Args::default();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--data-dir") => {
                parsed.data_dir = Some(args.next().ok_or("--data-dir needs a directory")?.into());
            }
            Some("--verbose") => parsed.verbose = true,
            Some("--fps") => parsed.fps = true,
            Some("--bench-startup") => parsed.bench_startup = true,
            Some("--bench-zap") => {
                let number = args.next_if(|a| a.to_str().is_some_and(|a| !a.starts_with("--")));
                parsed.bench_zap = Some(match number {
                    Some(number) => number
                        .to_string_lossy()
                        .parse()
                        .map_err(|_| "--bench-zap needs a channel number")?,
                    None => 1,
                });
            }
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
            Some("--add") => {
                let url = args.next().ok_or("--add needs a playlist URL")?;
                parsed.add = Some(url.to_string_lossy().into_owned());
            }
            Some("--play") if cfg!(debug_assertions) => {
                let number = args.next().ok_or("--play needs a channel number")?;
                let number = number
                    .to_string_lossy()
                    .parse()
                    .map_err(|_| "--play needs a number")?;
                parsed.play = Some(number);
            }
            Some("--help" | "-h") => return Err(USAGE.to_owned()),
            _ => return Err(format!("unknown argument {arg:?}\n{USAGE}")),
        }
    }
    Ok(parsed)
}

/// The desktop program: reads the arguments and runs until the window closes.
pub fn run_cli() -> ExitCode {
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

/// The Android entry point, called by `NativeActivity`.
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
// SAFETY: android-activity looks this symbol up by name, and nothing else defines it.
#[unsafe(no_mangle)]
fn android_main(android: slint::android::AndroidApp) {
    let root = android
        .internal_data_path()
        .unwrap_or_else(std::env::temp_dir);
    let dirs = platform::Dirs::resolve(Some(root));
    logging::init(Some(&dirs.cache), log::LevelFilter::Info);
    platform::android::init(&android);
    if let Err(err) = slint::android::init(android) {
        log::error!("could not start the window system: {err}");
        return;
    }
    if let Err(err) = start(&dirs, Args::default()) {
        log::error!("{err}");
    }
}

fn start(dirs: &platform::Dirs, args: Args) -> Result<(), String> {
    std::fs::create_dir_all(&dirs.data).map_err(|e| format!("data directory: {e}"))?;
    let locale = platform::DesktopLocale.locale();
    let store = tolocha_store::store::SqliteStore::open(&dirs.data, locale.as_deref())
        .map_err(|e| format!("could not open the database: {e}"))?;
    let logo_cache = store
        .logo_cache(
            Arc::new(app::SystemClock),
            tolocha_store::logos::DEFAULT_LIMIT_BYTES,
        )
        .map_err(|e| format!("logo cache: {e}"))?;
    let store: Arc<dyn Store> = Arc::new(store);
    let secrets = tolocha_store::secrets::open_secret_store(&dirs.data, platform::keyring_store());
    let library = Library::new(
        Arc::clone(&store),
        secrets,
        Arc::new(tolocha_net::UreqFetcher::for_playlists()),
        Arc::new(app::SystemClock),
    );
    if let Some(url) = &args.add {
        // Add a playlist before the window opens (validation and benchmark scripts).
        let source = tolocha_core::model::PlaylistSource::from_url(
            tolocha_core::redact::SecretUrl::new(url.as_str()),
        );
        library
            .add(
                tolocha_core::library::NewPlaylist::new(source),
                &tolocha_core::ports::CancelToken::new(),
                &mut |_| {},
            )
            .map_err(|e| format!("could not add the playlist: {e}"))?;
    }
    let settings = store
        .settings()
        .map_err(|e| format!("could not read settings: {e}"))?;
    let services = app::Services {
        store,
        library: Arc::new(library),
        picker: platform::file_picker(),
        workers: workers::Workers::new(2),
        search: std::sync::Arc::new(search_worker::SearchWorker::new()),
        logo_cache: Arc::new(logo_cache),
    };
    app::run(
        services,
        settings,
        app::Options {
            snapshot: args.snapshot,
            open_form: args.open_form,
            search: args.search,
            screen: args.screen,
            play: args.play,
            bench_zap: args.bench_zap,
            bench_startup: args.bench_startup,
            fps: args.fps,
        },
        playback_engine(),
    )
}

/// The libmpv engine and its video surface; without it the app still browses (FR-021).
fn playback_engine() -> Option<app::Engine> {
    use tolocha_player::mpv::MpvEngine;
    match MpvEngine::new() {
        Ok(engine) => {
            let factory = engine.surface_factory();
            Some(app::Engine {
                engine: Box::new(engine),
                surface: Box::new(move |on_update| Box::new(factory(on_update))),
            })
        }
        Err(err) => {
            log::error!("playback unavailable: {err}");
            None
        }
    }
}
