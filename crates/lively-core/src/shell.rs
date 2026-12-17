//! Connects `lively-shell`: tray menu, session end, update schedule and taskbar theme.
//! A private profile (`--no-desktop` or an explicit data directory) has none of them.
use crate::state::State;
use lively_models::{AppTheme, AppUpdateStatus, TaskbarTheme, WallpaperArrangement};
use lively_shell::{Shell, ShellConfig, ShellEvent, native::system, taskbar, tray, tray::Action};
use std::{
    cell::RefCell,
    collections::VecDeque,
    path::{Path, PathBuf},
    rc::Rc,
};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP},
};

/// Settings the shell was last given.
#[derive(Clone, PartialEq)]
struct Applied {
    tray_visible: bool,
    app_theme: AppTheme,
    taskbar_theme: TaskbarTheme,
    language: Option<String>,
}

impl Applied {
    fn from(state: &State) -> Self {
        Self {
            tray_visible: state.settings.sys_tray_icon,
            app_theme: state.settings.application_theme,
            taskbar_theme: state.settings.system_taskbar_theme,
            language: state.settings.language.clone(),
        }
    }
}

fn texts(language: Option<&str>) -> anyhow::Result<impl Fn(&str) -> String + 'static> {
    let resources = crate::resources::Resources::active(language.unwrap_or("en-US"))?;
    Ok(move |key: &str| resources.get(key).to_owned())
}

/// A screenshot whose average colour becomes the taskbar colour.
struct Accent {
    file_name: String,
    path: PathBuf,
}

pub struct Glue {
    shell: Shell,
    events: Rc<RefCell<VecDeque<ShellEvent>>>,
    applied: Applied,
    paused: bool,
    properties: Vec<String>,
    accent: Option<Accent>,
    captures: u32,
}

impl Glue {
    /// `end_session` and `release_instance` run inside the handler: Windows may end the
    /// process as soon as it returns.
    pub fn new(
        state: &State,
        end_session: impl Fn() + 'static,
        release_instance: impl Fn() + 'static,
    ) -> anyhow::Result<Self> {
        let applied = Applied::from(state);
        let events = Rc::new(RefCell::new(VecDeque::new()));
        let queue = events.clone();
        // SAFETY: returns the identifier of the calling thread.
        let thread = unsafe { GetCurrentThreadId() };
        let shell = Shell::new(
            ShellConfig {
                packaged: system::packaged(),
                debug_build: cfg!(debug_assertions),
                tray_visible: applied.tray_visible,
                app_theme: applied.app_theme,
                taskbar_theme: applied.taskbar_theme,
            },
            texts(applied.language.as_deref())?,
            move |_, event| match event {
                ShellEvent::ReleaseInstance => release_instance(),
                ShellEvent::EndSession => end_session(),
                event => {
                    queue.borrow_mut().push_back(event);
                    // SAFETY: wakes this thread's own loop with a pointer-free message.
                    unsafe {
                        let _ = PostThreadMessageW(thread, WM_APP, WPARAM(0), LPARAM(0));
                    }
                }
            },
        )?;
        Ok(Self {
            shell,
            events,
            applied,
            paused: false,
            properties: Vec::new(),
            accent: None,
            captures: 0,
        })
    }

    pub fn next_event(&self) -> Option<ShellEvent> {
        self.events.borrow_mut().pop_front()
    }

    /// Act on a queued event. Returns whether an update check ran.
    pub fn handle(
        &mut self,
        event: ShellEvent,
        state: &mut State,
        quit: &mut bool,
    ) -> anyhow::Result<bool> {
        match event {
            ShellEvent::Menu(action) => self.menu(action, state, quit)?,
            ShellEvent::UpdateCheckDue => {
                if let Err(error) = state.updater.check(
                    &lively_common::network::HttpDownloadService::default(),
                    &lively_models::default_app_version(),
                ) {
                    tracing::warn!(%error, "update check failed");
                }
                self.update_checked(state);
                return Ok(true);
            }
            ShellEvent::ThemeChanged(theme) => {
                tracing::debug!(theme = theme.0, "Windows theme changed");
            }
            ShellEvent::ReleaseInstance | ShellEvent::EndSession => {}
        }
        Ok(false)
    }

    fn menu(&mut self, action: Action, state: &mut State, quit: &mut bool) -> anyhow::Result<()> {
        if let Some(request) = action.ui_request() {
            let runner = state
                .runner
                .as_mut()
                .ok_or_else(|| anyhow::anyhow!("UI runner unavailable"))?;
            if let Err(error) = runner.request(request.launch_args, request.running_line) {
                tracing::error!(%error, "cannot show the UI");
            }
            return Ok(());
        }
        match action {
            Action::Close => {
                if let Some(wallpapers) = state.wallpapers.as_mut() {
                    wallpapers.close_all()?;
                }
                state.sync_layouts()?;
            }
            Action::TogglePause => {
                state.manual_pause = !state.manual_pause;
                if let Some(wallpapers) = state.wallpapers.as_mut() {
                    let message = if state.manual_pause { 7 } else { 8 };
                    wallpapers.message("", "", serde_json::json!({"Type":message}))?;
                }
            }
            Action::Change => change_wallpaper(state)?,
            Action::ReportBug => {
                if let Err(error) = state.show_diagnostic() {
                    tracing::error!(%error, "cannot open the diagnostic window");
                }
            }
            Action::Exit => {
                if let Some(runner) = state.runner.as_mut() {
                    runner.close()?;
                }
                self.shell.shutdown();
                *quit = true;
            }
            Action::Open | Action::Customise | Action::Update => {}
        }
        Ok(())
    }

    /// Bring the shell up to date with whatever changed, however it changed.
    pub fn sync(&mut self, state: &mut State) -> anyhow::Result<()> {
        let next = Applied::from(state);
        if next != self.applied {
            if next.tray_visible != self.applied.tray_visible {
                self.shell.set_tray_visible(next.tray_visible);
            }
            if next.app_theme != self.applied.app_theme {
                self.shell.set_app_theme(next.app_theme);
            }
            if next.language != self.applied.language {
                self.shell.set_texts(texts(next.language.as_deref())?);
            }
            let taskbar_changed = next.taskbar_theme != self.applied.taskbar_theme;
            self.applied = next;
            if taskbar_changed {
                if let Err(error) = self.shell.set_taskbar_theme(self.applied.taskbar_theme) {
                    tracing::warn!(%error, "taskbar theme");
                }
                self.request_accent(state);
            }
        }
        if state.manual_pause != self.paused {
            self.paused = state.manual_pause;
            self.shell.set_paused(self.paused);
        }
        let properties: Vec<String> = state
            .wallpapers
            .iter()
            .flat_map(|wallpapers| wallpapers.running.values())
            .filter(|running| Path::new(&running.property).is_file())
            .map(|running| running.property.clone())
            .collect();
        if properties != self.properties {
            self.shell
                .wallpapers_changed(properties.iter().map(|path| Some(path.as_str())));
            self.properties = properties;
        }
        Ok(())
    }

    pub fn wallpaper_error(&self, state: &State, message: &str) {
        self.shell.wallpaper_error(ui_visible(state), message);
    }

    pub fn update_checked(&self, state: &State) {
        self.shell
            .update_checked(AppUpdateStatus(state.updater.status), ui_visible(state));
    }

    /// The taskbar follows the wallpaper: get the colour of the one behind it.
    pub fn request_accent(&mut self, state: &State) {
        let Some(wallpapers) = state.wallpapers.as_ref() else {
            return;
        };
        let multiple = wallpapers.displays.len() > 1;
        let arrangement = state.settings.wallpaper_arrangement;
        let Some((id, running)) = wallpapers.running.iter().find(|(_, running)| {
            running.ready
                && taskbar::needs_accent(
                    self.applied.taskbar_theme,
                    multiple,
                    arrangement,
                    running.display.is_primary,
                )
        }) else {
            return;
        };
        if running.backend == crate::plugins::Backend::PictureApi {
            if let Some(file) = running.model.file_path.as_deref() {
                self.apply_accent(Path::new(file));
            }
            return;
        }
        self.captures += 1;
        let file_name = format!("accent-{}.jpg", self.captures);
        let path = state.paths.temp_dir.join(&file_name);
        match wallpapers.screenshot(id, &path.to_string_lossy()) {
            Ok(()) => self.accent = Some(Accent { file_name, path }),
            Err(error) => tracing::warn!(%error, "no screenshot for the taskbar colour"),
        }
    }

    /// A player answered a screenshot request, possibly ours.
    pub fn screenshot_reply(&mut self, file_name: &str, success: bool) {
        if let Some(accent) = self.accent.take_if(|a| a.file_name == file_name)
            && success
        {
            self.apply_accent(&accent.path);
            let _ = std::fs::remove_file(accent.path);
        }
    }

    fn apply_accent(&self, image: &Path) {
        let applied =
            taskbar::average_image(image).and_then(|colour| self.shell.set_taskbar_color(colour));
        if let Err(error) = applied {
            tracing::warn!(%error, "cannot take the taskbar colour from the wallpaper");
        }
    }
}

fn ui_visible(state: &State) -> bool {
    state
        .runner
        .as_ref()
        .is_some_and(crate::runner::Runner::visible)
}

/// Set random library wallpapers, one per display or one for all.
pub fn change_wallpaper(state: &mut State) -> anyhow::Result<()> {
    let library = PathBuf::from(
        state
            .settings
            .wallpaper_dir
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("library path missing"))?,
    );
    let Some(wallpapers) = state.wallpapers.as_mut() else {
        return Ok(());
    };
    let displays = wallpapers.displays.clone();
    let arrangement = state.settings.wallpaper_arrangement;
    let chosen = tray::change_wallpaper(
        &library,
        arrangement,
        displays.len(),
        tray::library_wallpaper(state.paths.clone()),
        tray::random_below(),
    );
    for (target, folder) in chosen {
        let display = match target {
            tray::Target::Primary => displays.iter().find(|d| d.is_primary),
            tray::Target::Display(index) => displays.get(index),
        };
        let monitor = display
            .and_then(|d| d.device_id.clone())
            .unwrap_or_default();
        if let Err(error) = wallpapers.set(
            &state.paths,
            &state.settings,
            &folder,
            &monitor,
            state.no_desktop,
        ) {
            tracing::error!(%error, folder = %folder.display(), "cannot change the wallpaper");
        }
        // Span and duplicate choose one wallpaper for all displays.
        if arrangement != WallpaperArrangement::per {
            break;
        }
    }
    state.sync_layouts()
}
