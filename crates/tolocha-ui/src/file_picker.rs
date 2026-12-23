//! Local playlist file selection (research.md R-18).
//!
//! The desktop picker (`rfd`) returns a path that the playlist keeps as a reference; Android's
//! Storage Access Framework returns a document that `TolochaActivity` copies into the app's
//! private storage.

use std::path::PathBuf;

use tolocha_core::model::PlaylistSource;
use tolocha_core::ports::BackupSink;

/// A file the user picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickedFile {
    /// Desktop: the file stays where it is and is read again on every refresh.
    Path(PathBuf),
    /// Android: a private copy of the picked document.
    Imported {
        original_name: String,
        stored: PathBuf,
    },
}

impl PickedFile {
    /// The playlist source for this file (data-model.md Playlist.source).
    pub fn into_source(self) -> PlaylistSource {
        match self {
            Self::Path(path) => PlaylistSource::File { path },
            Self::Imported {
                original_name,
                stored,
            } => PlaylistSource::ImportedFile {
                original_name,
                stored,
            },
        }
    }

    /// Name shown in the form.
    pub fn display_name(&self) -> String {
        match self {
            Self::Path(path) => path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned()),
            Self::Imported { original_name, .. } => original_name.clone(),
        }
    }
}

/// Opens the system file picker. Blocks until the user picks a file or cancels (`None`), so it
/// is called from a worker thread.
pub trait FilePicker: Send + Sync {
    fn pick_playlist(&self) -> Option<PickedFile>;

    /// A backup to import.
    fn pick_backup(&self) -> Result<Option<PickedBackup>, NoPicker> {
        Err(NoPicker)
    }

    /// Where to save a backup, proposing `name`.
    fn save_backup(&self, _name: &str) -> Result<Option<Box<dyn BackupSink>>, NoPicker> {
        Err(NoPicker)
    }
}

/// The system has nothing to choose files with: some televisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoPicker;

/// A backup file that can be read.
#[derive(Debug)]
pub struct PickedBackup {
    pub path: PathBuf,
    /// A private copy, removed when it is no longer needed.
    pub temporary: bool,
}

impl Drop for PickedBackup {
    fn drop(&mut self) {
        if self.temporary {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
