//! The always-running orchestration process. All mutable state lives on the main thread.
#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod child;
#[cfg(windows)]
pub mod commandline;
#[cfg(windows)]
pub mod diagnostic;
#[cfg(windows)]
pub mod host;
pub mod initializer;
#[cfg(windows)]
pub mod input;
#[cfg(windows)]
mod layered;
pub mod layouts;
#[cfg(windows)]
mod memory;
#[cfg(windows)]
mod message_window;
#[cfg(windows)]
pub mod mpv_download;
pub mod native_factory;
#[cfg(windows)]
pub mod native_players;
#[cfg(windows)]
pub mod packs;
#[cfg(windows)]
pub mod playback;
#[cfg(windows)]
pub mod player_host;
pub mod plugins;
#[cfg(windows)]
pub mod preview;
pub mod resources;
#[cfg(windows)]
pub mod rpc;
#[cfg(windows)]
pub mod runner;
#[cfg(windows)]
pub mod screensaver;
#[cfg(windows)]
pub mod session_end;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod splash;
pub mod state;
#[cfg(windows)]
pub mod telemetry;
pub mod updater;
#[cfg(windows)]
pub mod viewer;
#[cfg(windows)]
pub mod wallpapers;
#[cfg(windows)]
pub mod watchdog;
