//! How `lively-core` connects the shell. Running it shows a real tray icon until
//! "Exit" is chosen; it writes only to a temporary directory and leaves the Run
//! key, the taskbar and any message box alone.
use std::{cell::RefCell, collections::VecDeque, path::Path, rc::Rc};

use lively_common::CommonPaths;
use lively_models::{AppTheme, AppUpdateStatus, TaskbarTheme, WallpaperArrangement};
use lively_shell::{
    Shell, ShellConfig, ShellEvent, logging, startup, taskbar,
    tray::{self, Action},
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MSG, PostQuitMessage,
};

/// What the core does with the profile before it creates anything else.
fn start_up(paths: &CommonPaths) -> std::io::Result<logging::RunLog> {
    let log = logging::RunLog::open(&paths.log_dir, &logging::local_stamp())?;
    log.install()?;
    log.system_record(&lively_shell::native::system::system_record(env!(
        "CARGO_PKG_VERSION"
    )))?;
    let configured = paths.app_data_dir.join("Library");
    let prepared = startup::prepare_directories(paths, &configured, |_fallback| {
        // Store the fallback in Settings.WallpaperDir here.
        Ok(())
    })?;
    for warning in prepared.warnings {
        tracing::warn!("{warning}");
    }
    // The real core then calls, unless it runs without a desktop:
    // native::system::apply_windows_startup(
    //     startup::RUN_VALUE_NAME, settings.startup, &std::env::current_exe()?)
    Ok(log)
}

/// Act on one event. `ui_running` stands for the core's UI runner.
fn handle(shell: &Shell, event: ShellEvent, library: &Path, ui_running: bool) {
    match event {
        ShellEvent::Menu(action) => {
            if let Some(request) = action.ui_request() {
                // Running: write `running_line` to its stdin. Else start it
                // with `launch_args`.
                tracing::info!(ui_running, ?request, "show the UI");
                return;
            }
            match action {
                Action::TogglePause => {
                    // Flip the playback policy, then report the result, also
                    // when the CLI or the UI changed it.
                    let paused = !shell.menu().is_some_and(|menu| menu.paused);
                    shell.set_paused(paused);
                }
                Action::Change => {
                    let choice = tray::change_wallpaper(
                        library,
                        WallpaperArrangement::per,
                        1,
                        tray::library_wallpaper(CommonPaths::new(library, library)),
                        tray::random_below(),
                    );
                    // Set each wallpaper on its display.
                    tracing::info!(?choice, "change wallpaper");
                }
                Action::Close => tracing::info!("close all wallpapers"),
                Action::ReportBug => tracing::info!("open the diagnostic window, once"),
                Action::Exit => {
                    shell.shutdown();
                    // SAFETY: ends this thread's message loop.
                    unsafe { PostQuitMessage(0) };
                }
                _ => {}
            }
        }
        // Run the updater, then report every result.
        ShellEvent::UpdateCheckDue => shell.update_checked(AppUpdateStatus::uptodate, false),
        ShellEvent::ThemeChanged(theme) => tracing::info!(theme = theme.0, "restyle"),
        ShellEvent::ReleaseInstance => tracing::info!("release the single-instance guard"),
        ShellEvent::EndSession => {
            // Close wallpapers and restore the desktop here, before returning.
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join("lively-shell-example");
    let paths = CommonPaths::new(root.join("profile"), &root);
    let _log = start_up(&paths)?;
    let library = paths.app_data_dir.join("Library");

    // Handlers run inside message dispatch. A core whose state is owned by its
    // loop can queue events and drain the queue after DispatchMessageW; only
    // the two session events have to finish their work inside the handler.
    let queue: Rc<RefCell<VecDeque<ShellEvent>>> = Rc::default();
    let incoming = queue.clone();
    let shell_library = library.clone();
    let shell = Shell::new(
        ShellConfig {
            packaged: lively_shell::native::system::packaged(),
            debug_build: cfg!(debug_assertions),
            tray_visible: true,
            app_theme: AppTheme::Auto,
            taskbar_theme: TaskbarTheme::none,
        },
        // The core passes its RESX lookup here.
        str::to_owned,
        move |shell, event| {
            if matches!(event, ShellEvent::ReleaseInstance | ShellEvent::EndSession) {
                handle(shell, event, &shell_library, false);
            } else {
                incoming.borrow_mut().push_back(event);
            }
        },
    )?;

    // After loading or closing wallpapers.
    shell.wallpapers_changed([None]);
    // When a wallpaper fails.
    shell.wallpaper_error(false, "example error");
    // After a screenshot, when the taskbar follows the wallpaper.
    if taskbar::needs_accent(TaskbarTheme::none, false, WallpaperArrangement::per, true) {
        shell.set_taskbar_color(taskbar::average_image(Path::new("screenshot.jpg"))?)?;
    }

    let mut message = MSG::default();
    // SAFETY: the ordinary loop of the thread that created the shell.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        // SAFETY: a message just received on this thread.
        unsafe { DispatchMessageW(&message) };
        loop {
            let next = queue.borrow_mut().pop_front();
            let Some(event) = next else { break };
            handle(&shell, event, &library, false);
        }
    }
    Ok(())
}
