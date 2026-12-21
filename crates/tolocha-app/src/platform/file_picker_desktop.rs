//! Desktop file picker (research.md R-18): the XDG desktop portal on Linux, the native dialog
//! on Windows. The playlist keeps a reference to the picked path.

use tolocha_ui::file_picker::{FilePicker, PickedFile};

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
}
