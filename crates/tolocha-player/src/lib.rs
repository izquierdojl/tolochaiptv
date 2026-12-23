//! TolochaIPTV playback engine abstraction (contracts/player-engine.md).
//!
//! The UI and the app depend only on [`PlayerEngine`] and [`VideoSurface`]. The libmpv
//! implementation (`MpvEngine`) is the only code allowed to use `unsafe` in this crate; tests use
//! [`fake::FakeEngine`].
#![deny(unsafe_code)]

pub mod fake;
#[cfg(feature = "mpv")]
pub mod mpv;

use std::sync::mpsc::Receiver;

pub use tolocha_core::playback::{EngineError, EngineEvent, PlayRequest, PlaybackStats};

/// A playback engine. `play` never blocks: progress arrives as [`EngineEvent`]s.
pub trait PlayerEngine: Send {
    /// Opens the stream, cancelling whatever was playing.
    fn play(&mut self, request: PlayRequest) -> Result<(), EngineError>;
    fn stop(&mut self);
    /// Silences the sound without stopping; it stays for the channels played afterwards.
    fn set_muted(&mut self, muted: bool);
    /// Stops or goes on; receiving continues until the buffer is full. `play` starts unpaused.
    fn set_paused(&mut self, paused: bool);
    /// A relative jump within the buffer. The caller has already limited it: the engine does
    /// nothing with a jump beyond what it keeps.
    fn seek_by(&mut self, milliseconds: i64);

    /// Jumps to this point of a video, exactly; the caller has limited it. Where the source
    /// cannot jump freely and it is not loaded, nothing moves and `JumpIgnored` follows.
    fn seek_to(&mut self, milliseconds: i64);
    /// Changes the audio track (`None`: the default one) and drops what was buffered.
    fn select_audio(&mut self, id: Option<i64>);
    /// Shows a subtitle track, or none.
    fn select_subtitles(&mut self, id: Option<i64>);
    /// Starts or stops publishing [`EngineEvent::Stats`].
    fn set_stats(&mut self, enabled: bool);
    /// Channel where the engine publishes its events; consumed outside the UI thread.
    fn events(&self) -> Receiver<EngineEvent>;
}

/// Graphics context information handed to the surface by the UI toolkit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlApi {
    OpenGl,
    OpenGlEs,
}

/// What the surface needs to create its render context.
pub struct GlContextInfo<'a> {
    pub api: GlApi,
    /// Resolves OpenGL function pointers in the current context.
    pub get_proc_address: &'a dyn Fn(&std::ffi::CStr) -> *const std::ffi::c_void,
}

impl std::fmt::Debug for GlContextInfo<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GlContextInfo")
            .field("api", &self.api)
            .finish_non_exhaustive()
    }
}

/// Framebuffer the video is drawn into: 0 is the one the UI toolkit has bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FramebufferTarget {
    pub fbo: u32,
    /// The framebuffer is flipped vertically (OpenGL origin at the bottom).
    pub flip_y: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalSize {
    pub width: u32,
    pub height: u32,
}

/// Video drawn under the user interface. Called ONLY from the UI render thread, with the
/// graphics context current.
pub trait VideoSurface {
    fn init(&mut self, gl: &GlContextInfo<'_>) -> Result<(), EngineError>;
    /// Draws the latest frame into `fb` at `size`.
    fn render(&mut self, fb: FramebufferTarget, size: PhysicalSize);
    /// The frame was presented (needed for video sync).
    fn report_swap(&mut self);
    fn deinit(&mut self);
}
