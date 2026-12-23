//! Video, picture and stream players for Lively.
//!
//! * [`mpv`] starts and controls `mpv.exe`; it is used by `lively-core`.
//! * [`launch`] builds the command lines the core passes to this crate's player
//!   process and to external `vlc.exe`, and defines the player's exit codes.
//! * [`wmf`] and [`vlc`] are the two players behind `Lively.Player.Media.exe`.
#![cfg(windows)]

pub mod args;
pub mod geometry;
pub mod ipc;
pub mod launch;
pub mod mpv;
pub mod native;
pub mod picture;
pub mod vlc;
pub mod window;
pub mod wmf;
