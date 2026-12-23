//! TolochaIPTV application: platform entry points and dependency wiring.
// Only the exported Android entry point needs `unsafe`.
#![deny(unsafe_code)]

mod app;
mod diagnostics;
mod guide_worker;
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
       [--bench-startup] [--bench-zap [CHANNEL]] [--mem] [--video-sync audio|display-resample]
       [--display-fps HZ]";

/// The `video-sync` modes of mpv that `--video-sync` accepts (research.md R-27).
const VIDEO_SYNC_MODES: [&str; 2] = ["audio", "display-resample"];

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
    mem: bool,
    video_sync: Option<String>,
    /// The refresh rate of the display, for `--video-sync display-resample` where the platform
    /// cannot tell it (research.md R-27).
    display_fps: Option<f64>,
}

fn parse_args(args: impl Iterator<Item = std::ffi::OsString>) -> Result<Args, String> {
    parse_with(args, false)
}

/// The diagnostic options an Android intent carries as text (contracts/diagnostics.md): what is
/// unknown is ignored with a warning, so a typo never stops the app from starting.
#[cfg(any(target_os = "android", test))]
fn parse_intent_args(text: &str) -> Args {
    let args = split_intent_args(text).into_iter().map(Into::into);
    parse_with(args, true).unwrap_or_else(|message| {
        log::warn!("ignoring the intent options: {message}");
        Args::default()
    })
}

/// Splits the text of the `tolocha.args` extra by spaces.
#[cfg(any(target_os = "android", test))]
fn split_intent_args(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// `lenient` skips unknown options instead of failing, and never takes the development-only ones.
fn parse_with(
    args: impl Iterator<Item = std::ffi::OsString>,
    lenient: bool,
) -> Result<Args, String> {
    let mut args = args.peekable();
    let mut parsed = Args::default();
    while let Some(arg) = args.next() {
        let development = cfg!(debug_assertions) && !lenient;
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
            Some("--snapshot") if development => {
                parsed.snapshot = Some(args.next().ok_or("--snapshot needs a file")?.into());
            }
            Some("--open-form") if development => parsed.open_form = true,
            Some("--search") if development => {
                let query = args.next().ok_or("--search needs a query")?;
                parsed.search = Some(query.to_string_lossy().into_owned());
            }
            Some("--screen") if development => {
                let screen = args.next().ok_or("--screen needs playlists or settings")?;
                parsed.screen = Some(screen.to_string_lossy().into_owned());
            }
            Some("--add") => {
                let url = args.next().ok_or("--add needs a playlist URL")?;
                parsed.add = Some(url.to_string_lossy().into_owned());
            }
            Some("--play") if development => {
                let number = args.next().ok_or("--play needs a channel number")?;
                let number = number
                    .to_string_lossy()
                    .parse()
                    .map_err(|_| "--play needs a number")?;
                parsed.play = Some(number);
            }
            Some("--mem") if !cfg!(windows) => parsed.mem = true,
            Some("--video-sync") => {
                let mode = args.next().ok_or("--video-sync needs a mode")?;
                let mode = mode.to_string_lossy();
                if !VIDEO_SYNC_MODES.contains(&mode.as_ref()) {
                    return Err(format!(
                        "--video-sync takes {}",
                        VIDEO_SYNC_MODES.join(" or ")
                    ));
                }
                parsed.video_sync = Some(mode.into_owned());
            }
            Some("--display-fps") => {
                let rate = args.next().ok_or("--display-fps needs a rate in Hz")?;
                let rate: f64 = rate
                    .to_string_lossy()
                    .parse()
                    .map_err(|_| "--display-fps needs a number")?;
                if !(1.0..=1000.0).contains(&rate) {
                    return Err("--display-fps takes a rate between 1 and 1000 Hz".to_owned());
                }
                parsed.display_fps = Some(rate);
            }
            Some("--help" | "-h") if !lenient => return Err(USAGE.to_owned()),
            _ if lenient => log::warn!("ignoring the unknown option {arg:?}"),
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
    platform::android::init(&android);
    let args =
        platform::android::intent_args().map_or_else(Args::default, |t| parse_intent_args(&t));
    let level = if args.verbose {
        log::LevelFilter::Debug
    } else {
        log::LevelFilter::Info
    };
    logging::init(Some(&dirs.cache), level);
    if let Err(err) = slint::android::init(android) {
        log::error!("could not start the window system: {err}");
        return;
    }
    if let Err(err) = start(&dirs, args) {
        log::error!("{err}");
    }
}

fn start(dirs: &platform::Dirs, args: Args) -> Result<(), String> {
    let video_sync = args
        .video_sync
        .clone()
        .unwrap_or_else(|| "audio".to_owned());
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
    let secrets = tolocha_store::secrets::open_secret_store(&dirs.data, platform::keyring_store());
    let changes = tolocha_store::changes::SqliteChanges::new(store.clone(), Arc::clone(&secrets));
    let orphans = changes.clone();
    let backups = tolocha_store::backup::Backups::new(store.clone(), changes.clone());
    let secrets_for_sharing = Arc::clone(&secrets);
    let store: Arc<dyn Store> = Arc::new(store);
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
    // Idle until the user turns sharing on.
    let name = settings
        .device_name
        .clone()
        .unwrap_or_else(app::sharing::default_name);
    let sharing = tolocha_sync::Sharing::new(
        Arc::new(changes.clone()),
        secrets_for_sharing,
        tolocha_sync::Config::new(&name, std::env::consts::OS, env!("CARGO_PKG_VERSION")),
        Arc::new(app::sharing::on_event),
    );
    let services = app::Services {
        store,
        library: Arc::new(library),
        picker: platform::file_picker(),
        backups,
        sharing,
        changes,
        workers: workers::Workers::new(2),
        search: std::sync::Arc::new(search_worker::SearchWorker::new()),
        logo_cache: Arc::new(logo_cache),
        releases: Arc::new(tolocha_net::UreqFetcher::for_releases()),
        packages: Arc::new(tolocha_net::UreqFetcher::for_packages()),
        installer: platform::update_installer(),
        links: platform::links(),
        cache: dirs.cache.clone(),
        guides: Arc::new(tolocha_store::guide::SqliteGuides::new(&dirs.data)),
    };
    services.workers.run(move || {
        if let Err(err) = orphans.clean_orphan_secrets() {
            log::warn!("could not clean up secrets: {err}");
        }
    });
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
            mem: args.mem,
            video_sync: video_sync.clone(),
        },
        playback_engine(
            &video_sync,
            args.display_fps.or_else(platform::display_refresh_rate),
        ),
    )
}

/// The libmpv engine and its video surface; without it the app still browses (FR-021).
fn playback_engine(video_sync: &str, display_fps: Option<f64>) -> Option<app::Engine> {
    use tolocha_player::mpv::MpvEngine;
    match MpvEngine::with_video_sync(video_sync) {
        Ok(engine) => {
            // The render API of mpv does not know the display: `display-resample` needs its rate.
            if let Some(rate) = display_fps.filter(|_| video_sync != "audio") {
                engine.set_display_fps(rate);
                log::info!("display rate for mpv: {rate:.2} Hz");
            }
            let factory = engine.surface_factory();
            let read = engine.property_reader();
            Some(app::Engine {
                engine: Box::new(engine),
                surface: Box::new(move |on_update| Box::new(factory(on_update))),
                timing: Some(Box::new(move || diagnostics::SyncStats {
                    drops: count(&read, "frame-drop-count"),
                    delayed: count(&read, "vo-delayed-frame-count"),
                    mistimed: count(&read, "mistimed-frame-count"),
                    vsync_jitter: read("vsync-jitter").unwrap_or(0.0),
                    display_fps: read("estimated-display-fps").unwrap_or(0.0),
                })),
            })
        }
        Err(err) => {
            log::error!("playback unavailable: {err}");
            None
        }
    }
}

/// A counter of mpv; the ones that need `display-*` sync read as 0 without it.
fn count(read: &impl Fn(&str) -> Option<f64>, name: &str) -> i64 {
    // Counters are whole numbers well inside the range of `f64`.
    #[allow(clippy::cast_possible_truncation)]
    read(name).map_or(0, |v| v as i64)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use std::ffi::OsString;

    use super::*;

    fn parse(text: &str) -> Result<Args, String> {
        parse_args(text.split_whitespace().map(OsString::from))
    }

    #[test]
    fn parses_mem_and_video_sync() {
        let args = parse("--mem --video-sync display-resample --fps").unwrap();
        assert!(args.mem && args.fps);
        assert_eq!(args.video_sync.as_deref(), Some("display-resample"));
        assert!(parse("--video-sync audio").unwrap().video_sync.is_some());
        assert!(!parse("--fps").unwrap().mem);
    }

    #[test]
    fn parses_the_display_rate_and_refuses_nonsense() {
        assert_eq!(parse("--display-fps 50").unwrap().display_fps, Some(50.0));
        assert_eq!(
            parse("--display-fps 59.94").unwrap().display_fps,
            Some(59.94)
        );
        for bad in [
            "--display-fps",
            "--display-fps x",
            "--display-fps 0",
            "--display-fps 1001",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_a_video_sync_mode_it_does_not_know() {
        assert!(parse("--video-sync display-vdrop").is_err());
        assert!(parse("--video-sync").is_err());
    }

    #[test]
    fn splits_the_text_of_the_android_intent_extra() {
        let args = split_intent_args("  --bench-zap   10 --mem ");
        assert_eq!(args, ["--bench-zap", "10", "--mem"]);
        assert!(split_intent_args("").is_empty());
    }

    #[test]
    fn the_intent_text_ignores_what_it_does_not_know() {
        let args = parse_intent_args("--mem --turbo --video-sync display-resample");
        assert!(args.mem, "the known options still apply");
        assert_eq!(args.video_sync.as_deref(), Some("display-resample"));
        // An option that misses its value is dropped, the program still starts.
        assert!(parse_intent_args("--video-sync").video_sync.is_none());
        // Debug-only options never come from an intent.
        assert!(parse_intent_args("--snapshot x.ppm").snapshot.is_none());
    }
}
