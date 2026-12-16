//! Displays, desktop layering, input forwarding and playback rules.
//!
//! This crate knows about windows and monitors. It does not know about players,
//! settings files, RPC or the tray: `lively-core` owns those and drives this crate.

pub mod capture;
// The shared contract intentionally carries a full display snapshot by value.
#[allow(clippy::large_enum_variant)]
pub mod contract;
pub mod display;
pub mod events;
pub mod input;
pub mod layer;
pub mod monitor;
pub mod picture;
pub mod playback;
pub mod session;
#[cfg(test)]
mod tests;
pub mod thumbnail;
