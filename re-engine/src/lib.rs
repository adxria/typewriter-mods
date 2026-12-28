//! What the mods for games on the RE Engine have in common.
//!
//! The game must never crash or wait because of a mod. Text is sent from its
//! own thread, and everything that REFramework calls runs through a
//! [`Feature`], which catches errors and gives up when they repeat.

pub mod api;
pub mod config;
mod feature;
mod gui;
mod sender;
pub mod text;

pub use feature::Feature;
pub use gui::{components, is_shown, message, texts};
pub use sender::{Game, Sender, Spoken, Tab};

/// Errors only end up in the log, so a sentence is enough.
pub type Result<T> = std::result::Result<T, String>;
