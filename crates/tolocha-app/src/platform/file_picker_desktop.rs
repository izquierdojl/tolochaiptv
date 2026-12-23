//! Desktop file picker (research.md R-18): the XDG desktop portal on Linux, the native dialog
//! on Windows. The playlist keeps a reference to the picked path.

use std::fs::File;
use std::io::{self, Write};
use std::path::PathBuf;

use tolocha_core::ports::BackupSink;
use tolocha_ui::file_picker::{FilePicker, NoPicker, PickedBackup, PickedFile};

#[derive(Debug, Clone, Copy, Default)]
pub struct DesktopFilePicker;

impl FilePicker for DesktopFilePicker {
    fn pick_playlist(&self) -> Option<PickedFile> {
        rfd::FileDialog::new()
            .add_filter("M3U", &["m3u", "m3u8"])
            .add_filter("*", &["*"])
            .pick_file()
            .map(PickedFile::Path)
    }

    fn pick_backup(&self) -> Result<Option<PickedBackup>, NoPicker> {
        Ok(rfd::FileDialog::new()
            .add_filter("TolochaIPTV", &["tolocha"])
            .add_filter("*", &["*"])
            .pick_file()
            .map(|path| PickedBackup {
                path,
                temporary: false,
            }))
    }

    fn save_backup(&self, name: &str) -> Result<Option<Box<dyn BackupSink>>, NoPicker> {
        let chosen = rfd::FileDialog::new()
            .add_filter("TolochaIPTV", &["tolocha"])
            .set_file_name(name)
            .save_file();
        Ok(chosen.map(|path| Box::new(FileSink::new(path)) as Box<dyn BackupSink>))
    }
}

/// Writes next to the chosen file and takes its place only when everything is written.
struct FileSink {
    target: PathBuf,
    part: PathBuf,
    file: Option<File>,
}

impl FileSink {
    fn new(target: PathBuf) -> Self {
        let mut name = target.file_name().unwrap_or_default().to_os_string();
        name.push(".part");
        Self {
            part: target.with_file_name(name),
            target,
            file: None,
        }
    }

    fn file(&mut self) -> io::Result<&mut File> {
        if self.file.is_none() {
            self.file = Some(File::create(&self.part)?);
        }
        self.file.as_mut().ok_or_else(|| io::Error::other("closed"))
    }
}

impl Write for FileSink {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.file()?.write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file()?.flush()
    }
}

impl BackupSink for FileSink {
    fn commit(mut self: Box<Self>) -> io::Result<()> {
        self.file()?.sync_all()?;
        self.file = None;
        std::fs::rename(&self.part, &self.target)
    }
}

impl Drop for FileSink {
    fn drop(&mut self) {
        if self.file.take().is_some() || self.part.exists() {
            let _ = std::fs::remove_file(&self.part);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn the_chosen_file_only_appears_whole() {
        let dir = std::env::temp_dir().join(format!("tolocha-sink-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("copy.tolocha");
        std::fs::write(&target, "old").unwrap();

        let mut sink = Box::new(FileSink::new(target.clone()));
        sink.write_all(b"half").unwrap();
        drop(sink);
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

        let mut sink = Box::new(FileSink::new(target.clone()));
        sink.write_all(b"new").unwrap();
        sink.commit().unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        let _ = std::fs::remove_dir_all(dir);
    }
}
