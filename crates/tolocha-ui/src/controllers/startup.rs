//! What happens when a playlist opens at start-up (FR-031, FR-037).

use tolocha_core::model::StartupChannel;

use crate::controllers::browse::Entry;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupAction {
    Nothing,
    /// Show the "Continuar: <canal>" banner.
    Offer(Entry),
    /// "Canal de arranque: último visto": play it right away.
    Play(u32),
}

/// `last` is the most recent history entry, resolved against the current snapshot.
pub fn startup_action(setting: StartupChannel, last: Option<Entry>) -> StartupAction {
    match last {
        Some(entry) if entry.channel.is_some() => match (setting, entry.channel) {
            (StartupChannel::LastWatched, Some(channel)) => StartupAction::Play(channel),
            _ => StartupAction::Offer(entry),
        },
        _ => StartupAction::Nothing,
    }
}
