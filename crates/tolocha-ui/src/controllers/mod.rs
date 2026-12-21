//! View controllers: plain state machines driven by [`crate::input::Action`]s and service
//! results, independent of Slint so they can be tested without a window.

pub mod browse;
pub mod confirm;
pub mod context_menu;
pub mod long_press;
pub mod notifications;
pub mod player;
pub mod playlist_form;
pub mod playlists;
pub mod search;
pub mod settings;
pub mod startup;
