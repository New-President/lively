//! Read-only demonstration: cargo run -p lively-desktop --example playback_readonly -- 10
use lively_desktop::monitor::PlaybackMonitor;
use lively_models::SettingsModel;
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::FILETIME,
    System::Threading::{GetCurrentProcess, GetProcessTimes},
};
fn cpu() -> windows::core::Result<u64> {
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: GetCurrentProcess is a borrowed pseudo-handle; all four outputs are writable FILETIMEs.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )?;
    }
    Ok(
        ((kernel.dwHighDateTime as u64) << 32 | kernel.dwLowDateTime as u64)
            + ((user.dwHighDateTime as u64) << 32 | user.dwLowDateTime as u64),
    )
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let seconds = std::env::args()
        .nth(1)
        .unwrap_or("10".into())
        .parse::<u64>()?;
    let settings = SettingsModel::default();
    let mut monitor = PlaybackMonitor::new()?;
    for display in lively_desktop::display::enumerate()? {
        println!(
            "display: {:?}, work={:?}, primary={}, dpi={:?}, id={:?}",
            display.monitor.bounds,
            display.monitor.working_area,
            display.monitor.is_primary,
            display.dpi,
            display.monitor.device_id
        );
    }
    println!("initial lock state: {}", monitor.state.locked);
    let start = Instant::now();
    let before = cpu()?;
    let mut first = true;
    while start.elapsed() < Duration::from_secs(seconds) {
        for command in monitor.tick(&settings)? {
            println!("would send: {command:?}");
        }
        if first {
            let mut windows = Vec::new();
            lively_common::platform::visible_top_level_windows(&mut windows)?;
            println!(
                "visible windows={}, remote={}, battery={}, saver={}, locked={}",
                windows.len(),
                monitor.state.remote,
                monitor.state.battery,
                monitor.state.power_saver,
                monitor.state.locked
            );
            first = false;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    println!(
        "PROVISIONAL (busy machine): own CPU time {:.6}s across {:.3}s wall time; no performance-budget claim",
        (cpu()? - before) as f64 / 10_000_000.,
        start.elapsed().as_secs_f64()
    );
    Ok(())
}
