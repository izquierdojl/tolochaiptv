//! Scripted engine for tests: records every request and publishes the events it is told to.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};

use crate::{EngineError, EngineEvent, PlayRequest, PlayerEngine};

/// What the fake engine was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum Call {
    Play(PlayRequest),
    Stop,
    SetMuted(bool),
    SetPaused(bool),
    SeekBy(i64),
    SeekTo(i64),
    SelectAudio(Option<i64>),
    SelectSubtitles(Option<i64>),
    SetStats(bool),
}

#[derive(Debug, Default)]
struct Shared {
    calls: Vec<Call>,
    subscribers: Vec<Sender<EngineEvent>>,
    /// Events published right after each `play`.
    on_play: Vec<EngineEvent>,
    muted: bool,
    fail_play: Option<EngineError>,
}

/// A [`PlayerEngine`] without video. Clones share the same state, so a test can keep one
/// handle to emit events and inspect calls while the code under test owns another.
#[derive(Debug, Clone, Default)]
pub struct FakeEngine {
    shared: Arc<Mutex<Shared>>,
}

impl FakeEngine {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Events to publish after every successful `play` (for example `Opening`, `FirstFrame`).
    pub fn script_on_play(&self, events: Vec<EngineEvent>) {
        self.lock().on_play = events;
    }

    /// Makes the next calls to `play` fail synchronously with `error`.
    pub fn fail_play_with(&self, error: Option<EngineError>) {
        self.lock().fail_play = error;
    }

    /// Publishes an event to every receiver.
    pub fn emit(&self, event: EngineEvent) {
        let mut shared = self.lock();
        shared
            .subscribers
            .retain(|tx| tx.send(event.clone()).is_ok());
    }

    pub fn muted(&self) -> bool {
        self.lock().muted
    }

    pub fn calls(&self) -> Vec<Call> {
        self.lock().calls.clone()
    }
}

impl PlayerEngine for FakeEngine {
    fn play(&mut self, request: PlayRequest) -> Result<(), EngineError> {
        let scripted = {
            let mut shared = self.lock();
            if let Some(error) = shared.fail_play {
                return Err(error);
            }
            shared.calls.push(Call::Play(request));
            shared.on_play.clone()
        };
        for event in scripted {
            self.emit(event);
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.lock().calls.push(Call::Stop);
    }

    fn set_muted(&mut self, muted: bool) {
        let mut shared = self.lock();
        shared.muted = muted;
        shared.calls.push(Call::SetMuted(muted));
    }

    fn set_paused(&mut self, paused: bool) {
        self.lock().calls.push(Call::SetPaused(paused));
    }

    fn seek_by(&mut self, milliseconds: i64) {
        self.lock().calls.push(Call::SeekBy(milliseconds));
    }

    fn seek_to(&mut self, milliseconds: i64) {
        self.lock().calls.push(Call::SeekTo(milliseconds));
    }

    fn select_audio(&mut self, id: Option<i64>) {
        self.lock().calls.push(Call::SelectAudio(id));
    }

    fn select_subtitles(&mut self, id: Option<i64>) {
        self.lock().calls.push(Call::SelectSubtitles(id));
    }

    fn set_stats(&mut self, enabled: bool) {
        self.lock().calls.push(Call::SetStats(enabled));
    }

    fn events(&self) -> Receiver<EngineEvent> {
        let (tx, rx) = mpsc::channel();
        self.lock().subscribers.push(tx);
        rx
    }
}
