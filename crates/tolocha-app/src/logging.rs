//! Minimal logger (research.md R-12): stderr plus a 1 MB rotating file in the cache directory.
//!
//! Messages must only carry URLs as `RedactedUrl` (constitution VII); this logger does not
//! inspect them.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use log::{LevelFilter, Log, Metadata, Record};

/// Size at which the log file is rotated.
pub const MAX_LOG_BYTES: u64 = 1024 * 1024;
const FILE_NAME: &str = "tolochaiptv.log";

struct Sink {
    file: Option<File>,
    written: u64,
}

struct Logger {
    /// On Android stderr goes nowhere: the lines also go to logcat.
    #[cfg(target_os = "android")]
    logcat: android_logger::AndroidLogger,
    level: LevelFilter,
    path: Option<PathBuf>,
    sink: Mutex<Sink>,
}

impl Logger {
    fn rotate(&self, sink: &mut Sink) {
        let Some(path) = &self.path else { return };
        sink.file = None;
        let _ = fs::rename(path, path.with_extension("log.1"));
        sink.file = open(path);
        sink.written = 0;
    }
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        // Dependencies only report warnings and errors.
        let ours = metadata.target().starts_with("tolocha");
        metadata.level() <= if ours { self.level } else { LevelFilter::Warn }
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{} {:<5} {}: {}\n",
            unix_seconds(),
            record.level(),
            record.target(),
            record.args()
        );
        let _ = std::io::stderr().write_all(line.as_bytes());
        #[cfg(target_os = "android")]
        self.logcat.log(record);
        let mut sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        if sink.written + line.len() as u64 > MAX_LOG_BYTES {
            self.rotate(&mut sink);
        }
        if let Some(file) = sink.file.as_mut()
            && file.write_all(line.as_bytes()).is_ok()
        {
            sink.written += line.len() as u64;
        }
    }

    fn flush(&self) {
        let mut sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(file) = sink.file.as_mut() {
            let _ = file.flush();
        }
    }
}

fn open(path: &Path) -> Option<File> {
    OpenOptions::new().create(true).append(true).open(path).ok()
}

fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Installs the logger. `dir` is where the log file goes; `None` logs to stderr only.
pub fn init(dir: Option<&Path>, level: LevelFilter) {
    let path = dir.and_then(|d| fs::create_dir_all(d).ok().map(|()| d.join(FILE_NAME)));
    let file = path.as_deref().and_then(open);
    let written = file
        .as_ref()
        .and_then(|f| f.metadata().ok())
        .map_or(0, |m| m.len());
    let logger = Logger {
        #[cfg(target_os = "android")]
        logcat: android_logger::AndroidLogger::new(
            android_logger::Config::default()
                .with_tag("TolochaIPTV")
                .with_max_level(level),
        ),
        level,
        path,
        sink: Mutex::new(Sink { file, written }),
    };
    if log::set_boxed_logger(Box::new(logger)).is_ok() {
        log::set_max_level(level);
    }
}
