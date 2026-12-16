//! Lively core: tray, desktop layer, wallpapers, playback rules, screensaver, RPC server.
// As upstream, a GUI program: starting with Windows must not open a console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> anyhow::Result<()> {
    lively_core::host::run()
}
