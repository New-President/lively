//! Connects `lively-shell`: tray menu, session end, update schedule and taskbar theme.
//! A private profile (`--no-desktop` or an explicit data directory) has none of them.
use crate::state::State;
use lively_models::{AppTheme, AppUpdateStatus, TaskbarTheme, WallpaperArrangement};
use lively_shell::{Shell, ShellConfig, ShellEvent, native::system, taskbar, tray, tray::Action};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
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
    let resources =
        crate::resources::Resources::active(crate::resources::requested_language(language))?;
    Ok(move |key: &str| resources.get(key).to_owned())
}

struct Capture {
    player: String,
    path: PathBuf,
    desktop: bool,
    accent: bool,
}

#[derive(Default)]
struct WallpaperCaptures {
    pending: BTreeMap<String, Capture>,
    next: u64,
}

fn needs_accent(
    state: &State,
    engine: &crate::wallpapers::Wallpapers,
    running: &crate::wallpapers::Running,
) -> bool {
    taskbar::needs_accent(
        state.settings.system_taskbar_theme,
        engine.displays.len() > 1,
        state.settings.wallpaper_arrangement,
        running.display.is_primary,
    )
}

impl WallpaperCaptures {
    fn request(&mut self, state: &State, id: &str, wallpaper_loaded: bool) -> anyhow::Result<()> {
        let Some(engine) = state.wallpapers.as_ref() else {
            return Ok(());
        };
        let Some(running) = engine.running.get(id).filter(|running| {
            running.ready && running.backend != crate::plugins::Backend::PictureApi
        }) else {
            return Ok(());
        };
        let desktop = wallpaper_loaded && state.settings.desktop_auto_wallpaper;
        let accent = needs_accent(state, engine, running);
        if !desktop && !accent {
            return Ok(());
        }

        self.next += 1;
        let name = format!("wallpaper-capture-{}.jpg", self.next);
        let directory = if desktop {
            &state.paths.screenshot_dir
        } else {
            &state.paths.temp_dir
        };
        // PKG-04: upstream resolves the folder first and fails the capture when it is missing.
        let path =
            lively_common::platform::system::validate_and_resolve_path(directory)?.join(&name);
        engine.screenshot(id, &path.to_string_lossy())?;
        self.pending.insert(
            name,
            Capture {
                player: id.to_owned(),
                path,
                desktop,
                accent,
            },
        );
        Ok(())
    }

    fn reply(
        &mut self,
        state: &State,
        (id, name): (&str, &str),
        success: bool,
        set_picture: impl FnOnce(
            &lively_models::DisplayMonitor,
            &str,
            &lively_models::SettingsModel,
        ) -> anyhow::Result<()>,
        set_accent: impl FnOnce([u8; 3]) -> std::io::Result<()>,
    ) -> anyhow::Result<()> {
        if self
            .pending
            .get(name)
            .is_none_or(|capture| capture.player != id)
        {
            return Ok(());
        }
        let capture = self.pending.remove(name).expect("matching capture");
        if success
            && let Some(engine) = state.wallpapers.as_ref()
            && let Some(running) = engine.running.get(id).filter(|running| running.ready)
        {
            if capture.accent
                && needs_accent(state, engine, running)
                && let Err(error) = taskbar::average_image(&capture.path).and_then(set_accent)
            {
                tracing::warn!(%error, "cannot take the taskbar colour from the wallpaper");
            }
            if capture.desktop && state.settings.desktop_auto_wallpaper {
                return set_picture(
                    &running.display,
                    &capture.path.to_string_lossy(),
                    &state.settings,
                );
            }
        }
        let _ = std::fs::remove_file(capture.path);
        Ok(())
    }
}

pub struct Glue {
    shell: Shell,
    events: Rc<RefCell<VecDeque<ShellEvent>>>,
    applied: Applied,
    paused: bool,
    busy: bool,
    properties: Vec<String>,
    captures: WallpaperCaptures,
    picture_accent: Option<lively_desktop::contract::WallpaperId>,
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
        let tray_owner = state.paths.app_data_dir.join("TrayWindow.json");
        let backends = lively_shell::Backends {
            icon: Box::new(move |window, message| {
                let icon = lively_shell::native::icon::WinIcon::new(window, message)?;
                icon.remember_owner(&tray_owner);
                Ok(Box::new(icon))
            }),
            ..lively_shell::Backends::windows()
        };
        Self::with_backends(
            state,
            ShellConfig {
                packaged: system::packaged(),
                debug_build: cfg!(debug_assertions),
                tray_visible: applied.tray_visible,
                app_theme: applied.app_theme,
                taskbar_theme: applied.taskbar_theme,
            },
            backends,
            end_session,
            release_instance,
        )
    }

    pub(crate) fn with_backends(
        state: &State,
        config: ShellConfig,
        backends: lively_shell::Backends,
        end_session: impl Fn() + 'static,
        release_instance: impl Fn() + 'static,
    ) -> anyhow::Result<Self> {
        let applied = Applied::from(state);
        let events = Rc::new(RefCell::new(VecDeque::new()));
        let queue = events.clone();
        // SAFETY: returns the identifier of the calling thread.
        let thread = unsafe { GetCurrentThreadId() };
        let shell = Shell::with_backends(
            config,
            backends,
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
            busy: false,
            properties: Vec::new(),
            captures: WallpaperCaptures::default(),
            picture_accent: None,
        })
    }

    #[cfg(test)]
    pub(crate) fn shell(&self) -> &Shell {
        &self.shell
    }

    pub fn shutdown(&self) {
        self.shell.shutdown();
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
        self.handle_with(
            event,
            state,
            &lively_common::network::HttpDownloadService::default(),
            quit,
        )
    }

    pub(crate) fn handle_with(
        &mut self,
        event: ShellEvent,
        state: &mut State,
        transport: &impl crate::updater::Transport,
        quit: &mut bool,
    ) -> anyhow::Result<bool> {
        match event {
            ShellEvent::Menu(action) => menu(action, state, quit)?,
            ShellEvent::UpdateCheckDue => {
                if let Err(error) = state
                    .updater
                    .check(transport, &lively_models::default_app_version())
                {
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
                self.picture_accent = None;
                self.request_accent(state);
            }
        }
        self.sync_picture_accent(state);
        if state.manual_pause != self.paused {
            self.paused = state.manual_pause;
            self.shell.set_paused(self.paused);
        }
        if state.busy != self.busy {
            self.busy = state.busy;
            self.shell.set_busy(self.busy);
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

    fn request_accent(&mut self, state: &State) {
        if let Some(engine) = state.wallpapers.as_ref()
            && let Some((id, _)) = engine
                .running
                .iter()
                .find(|(_, running)| running.ready && needs_accent(state, engine, running))
            && let Err(error) = self.captures.request(state, id, false)
        {
            tracing::warn!(%error, "no screenshot for the taskbar colour");
        }
    }

    // The Windows picture API has no player window. Its image is already available.
    fn sync_picture_accent(&mut self, state: &State) {
        let picture = state.wallpapers.as_ref().and_then(|engine| {
            engine.running.values().find(|running| {
                running.backend == crate::plugins::Backend::PictureApi
                    && needs_accent(state, engine, running)
            })
        });
        let next = picture.map(|running| running.id);
        if next != self.picture_accent {
            self.picture_accent = next;
            if let Some(path) = picture.and_then(|running| running.model.file_path.as_deref()) {
                self.apply_accent(Path::new(path));
            }
        }
    }

    pub fn wallpaper_loaded(&mut self, state: &State, id: &str) {
        if let Err(error) = self.captures.request(state, id, true) {
            tracing::warn!(%error, "cannot capture the loaded wallpaper");
        }
    }

    /// A player answered a screenshot request, possibly ours.
    pub fn screenshot_reply(&mut self, state: &State, id: &str, file_name: &str, success: bool) {
        if let Err(error) = self.captures.reply(
            state,
            (id, file_name),
            success,
            crate::native_factory::set_picture_file,
            |rgb| self.shell.set_taskbar_color(rgb),
        ) {
            tracing::warn!(%error, "cannot set the Windows wallpaper from the screenshot");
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

fn menu(action: Action, state: &mut State, quit: &mut bool) -> anyhow::Result<()> {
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
        Action::TogglePause => state.manual_pause = !state.manual_pause,
        Action::Change => change_wallpaper(state)?,
        Action::ReportBug => {
            if let Err(error) = state.show_diagnostic() {
                tracing::error!(%error, "cannot open the diagnostic window");
            }
        }
        Action::Exit => *quit = true,
        Action::Open | Action::Customise | Action::Update => {}
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wallpapers::{Wallpapers, WindowLayer};
    use lively_models::{DisplayMonitor, Rectangle, WallpaperLayoutModel};
    use serde_json::json;

    // Every OS effect goes to a fake; the shell's message window is owned by this test.
    fn isolated_glue(state: &State, packaged: bool) -> (Glue, Rc<RefCell<Vec<taskbar::Accent>>>) {
        struct Icon;
        impl tray::NotificationIcon for Icon {
            fn set(&mut self, _: bool, _: bool) -> std::io::Result<()> {
                Ok(())
            }
            fn balloon(&mut self, _: &str, _: &str, _: u32) -> std::io::Result<()> {
                Ok(())
            }
        }
        struct Taskbars(Rc<RefCell<Vec<taskbar::Accent>>>);
        impl taskbar::TaskbarSystem for Taskbars {
            fn apply_all(&mut self, accent: taskbar::Accent) -> std::io::Result<()> {
                self.0.borrow_mut().push(accent);
                Ok(())
            }
            fn reset_all(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let accents = Rc::new(RefCell::new(Vec::new()));
        let applied = Applied::from(state);
        let glue = Glue::with_backends(
            state,
            ShellConfig {
                packaged,
                debug_build: true,
                tray_visible: true,
                app_theme: applied.app_theme,
                taskbar_theme: applied.taskbar_theme,
            },
            lively_shell::Backends {
                icon: Box::new(|_, _| Ok(Box::new(Icon))),
                taskbar: Box::new(Taskbars(accents.clone())),
                windows_version: (10, 0, 19045, 0),
                taskbar_conflict: None,
                windows_theme: Box::new(|| AppTheme::Dark),
                register_restart: Box::new(|_| Ok(())),
                clock: Box::new(|| std::time::Duration::ZERO),
            },
            || {},
            || {},
        )
        .unwrap();
        (glue, accents)
    }

    #[test]
    // TRAY-04: inspect the menu created by the same Glue constructor used by the app.
    fn core_shell_menu_preserves_order_and_packaged_update_omission() {
        use Action::*;
        let root = tempfile::tempdir().unwrap();
        let state = State::open(root.path(), true).unwrap();
        for packaged in [false, true] {
            let (glue, _) = isolated_glue(&state, packaged);
            let actions: Vec<_> = glue
                .shell
                .menu()
                .unwrap()
                .items()
                .iter()
                .map(|item| item.action)
                .collect();
            let mut expected = vec![
                Some(Open),
                None,
                Some(Close),
                Some(TogglePause),
                Some(Change),
                Some(Customise),
            ];
            if !packaged {
                expected.extend([None, Some(Update)]);
            }
            expected.extend([None, Some(ReportBug), None, Some(Exit)]);
            assert_eq!(actions, expected);
            glue.shutdown();
        }
    }

    // TASK-04/05/06/08/09: production settings sync and screenshot colour path,
    // with all taskbar applications captured by the injected backend.
    fn check_taskbar_policy(theme: TaskbarTheme, accent_state: u32, gradient: u32) {
        use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_TIMER};
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.settings.system_taskbar_theme = TaskbarTheme::none;
        let (mut glue, accents) = isolated_glue(&state, false);
        let screenshot = root.path().join("colour.png");
        image::RgbImage::from_pixel(2, 2, image::Rgb([0x12, 0x34, 0x56]))
            .save(&screenshot)
            .unwrap();
        state.settings.system_taskbar_theme = theme;
        glue.sync(&mut state).unwrap();
        if matches!(
            theme,
            TaskbarTheme::wallpaper | TaskbarTheme::wallpaperFluent
        ) {
            glue.apply_accent(&screenshot);
        }
        accents.borrow_mut().clear();
        // SAFETY: sends a scalar timer message only to this test's shell window.
        unsafe {
            SendMessageW(
                glue.shell.window(),
                WM_TIMER,
                Some(WPARAM(1)),
                Some(LPARAM(0)),
            );
        }
        let seen = accents.borrow();
        assert_eq!(seen.len(), 1, "{theme:?}");
        assert_eq!(
            (seen[0].state, seen[0].gradient),
            (accent_state, gradient),
            "{theme:?}"
        );
        glue.shutdown();
    }

    #[test]
    fn core_shell_clear_policy() {
        check_taskbar_policy(TaskbarTheme::clear, 2, 0x00ff_ffff);
    }
    #[test]
    fn core_shell_blur_policy() {
        check_taskbar_policy(TaskbarTheme::blur, 3, 0);
    }
    #[test]
    fn core_shell_fluent_policy() {
        check_taskbar_policy(TaskbarTheme::fluent, 4, 0x0a00_0000);
    }
    #[test]
    fn core_shell_wallpaper_policy() {
        check_taskbar_policy(TaskbarTheme::wallpaper, 2, 0xc856_3412);
    }
    #[test]
    fn core_shell_wallpaper_fluent_policy() {
        check_taskbar_policy(TaskbarTheme::wallpaperFluent, 4, 0x7d56_3412);
    }

    #[test]
    // PKG-04: the capture folder is resolved first; a missing one fails the request and the
    // player is never asked to write there.
    fn a_missing_screenshot_folder_fails_the_capture_request() {
        let root = tempfile::tempdir().unwrap();
        let mut state = capture_state(root.path());
        let (sender, mut commands) = tokio::sync::mpsc::unbounded_channel();
        let mut engine = Wallpapers::new(test_displays(1), Box::new(WindowLayer), sender);
        engine
            .set(
                &state.paths,
                &state.settings,
                root.path(),
                "virtual-1",
                true,
            )
            .unwrap();
        state.wallpapers = Some(engine);
        let _ = commands.try_recv().unwrap();
        state
            .wallpapers
            .as_mut()
            .unwrap()
            .event(
                json!({"id":"1","msg":{"Type":2}}),
                state.settings.wallpaper_arrangement,
            )
            .unwrap();
        while commands.try_recv().is_ok() {}
        let mut pictures = WallpaperCaptures::default();
        state.settings.desktop_auto_wallpaper = true;
        state.paths.screenshot_dir = root.path().join("absent");
        assert!(pictures.request(&state, "1", true).is_err());
        assert!(commands.try_recv().is_err(), "no screenshot command");
        std::fs::create_dir(&state.paths.screenshot_dir).unwrap();
        pictures.request(&state, "1", true).unwrap();
        assert_eq!(commands.try_recv().unwrap()["msg"]["Type"], 6);
    }

    #[test]
    fn desktop_picture_uses_the_loaded_players_capture_and_display() {
        let root = tempfile::tempdir().unwrap();
        let mut state = capture_state(root.path());
        let (sender, mut commands) = tokio::sync::mpsc::unbounded_channel();
        let mut engine = Wallpapers::new(test_displays(2), Box::new(WindowLayer), sender);
        engine
            .set(
                &state.paths,
                &state.settings,
                root.path(),
                "virtual-2",
                true,
            )
            .unwrap();
        state.wallpapers = Some(engine);
        assert!(commands.try_recv().unwrap().get("create").is_some());
        let mark_loaded = |state: &mut State| {
            state
                .wallpapers
                .as_mut()
                .unwrap()
                .event(
                    json!({"id":"1","msg":{"Type":2}}),
                    state.settings.wallpaper_arrangement,
                )
                .unwrap();
        };

        let mut pictures = WallpaperCaptures::default();
        state.settings.desktop_auto_wallpaper = true;
        pictures.request(&state, "1", true).unwrap();
        assert!(commands.try_recv().is_err(), "captured before loading");
        mark_loaded(&mut state);
        assert_eq!(commands.try_recv().unwrap()["msg"]["Type"], 9);
        state.settings.desktop_auto_wallpaper = false;
        pictures.request(&state, "1", true).unwrap();
        assert!(commands.try_recv().is_err(), "captured with setting off");
        state.settings.desktop_auto_wallpaper = true;
        pictures.request(&state, "1", true).unwrap();

        let command = commands.try_recv().unwrap();
        assert_eq!(command["id"], "1");
        assert_eq!(command["msg"]["Type"], 6);
        assert_eq!(command["msg"]["Format"], 0);
        let path = Path::new(command["msg"]["FilePath"].as_str().unwrap());
        assert!(path.starts_with(&state.paths.screenshot_dir));
        let name = path.file_name().unwrap().to_str().unwrap();
        pictures
            .reply(
                &state,
                ("other", name),
                true,
                |_, _, _| panic!("wrong player"),
                |_| panic!("wrong player"),
            )
            .unwrap();
        std::fs::write(path, "stand-in screenshot").unwrap();
        let mut applied = None;
        pictures
            .reply(
                &state,
                ("1", name),
                true,
                |display, file, settings| {
                    assert!(settings.desktop_auto_wallpaper);
                    assert_eq!(
                        std::fs::read_to_string(file).unwrap(),
                        "stand-in screenshot"
                    );
                    applied = Some((display.device_id.clone().unwrap(), PathBuf::from(file)));
                    Ok(())
                },
                |_| panic!("wallpaper theme is off"),
            )
            .unwrap();
        assert_eq!(applied, Some(("virtual-2".to_owned(), path.to_owned())));
        assert!(path.is_file());
    }

    #[test]
    fn accent_recomputes_from_the_primary_loaded_wallpapers_screenshot() {
        let root = tempfile::tempdir().unwrap();
        let mut state = capture_state(root.path());
        state.settings.system_taskbar_theme = TaskbarTheme::wallpaperFluent;
        let (sender, mut commands) = tokio::sync::mpsc::unbounded_channel();
        let mut engine = Wallpapers::new(test_displays(2), Box::new(WindowLayer), sender);
        for (monitor, id) in [("virtual-2", "1"), ("virtual-1", "2")] {
            engine
                .set(&state.paths, &state.settings, root.path(), monitor, true)
                .unwrap();
            assert!(commands.try_recv().unwrap().get("create").is_some());
            engine
                .event(
                    json!({"id":id,"msg":{"Type":2}}),
                    state.settings.wallpaper_arrangement,
                )
                .unwrap();
            assert_eq!(commands.try_recv().unwrap()["msg"]["Type"], 9);
        }
        state.wallpapers = Some(engine);
        let mut captures = WallpaperCaptures::default();
        captures.request(&state, "1", true).unwrap();
        assert!(
            commands.try_recv().is_err(),
            "the secondary display requested an accent"
        );
        for rgb in [[255, 0, 0], [0, 0, 255]] {
            captures.request(&state, "2", true).unwrap();
            let command = commands.try_recv().unwrap();
            assert_eq!(command["id"], "2");
            assert_eq!(command["msg"]["Type"], 6);
            let path = Path::new(command["msg"]["FilePath"].as_str().unwrap());
            image::RgbImage::from_pixel(8, 8, image::Rgb(rgb))
                .save(path)
                .unwrap();
            let mut applied = None;
            captures
                .reply(
                    &state,
                    ("2", path.file_name().unwrap().to_str().unwrap()),
                    true,
                    |_, _, _| panic!("desktop picture is off"),
                    |colour| {
                        applied = Some(colour);
                        Ok(())
                    },
                )
                .unwrap();
            let applied = applied.expect("the screenshot produced an accent");
            assert!(
                applied
                    .into_iter()
                    .zip(rgb)
                    .all(|(actual, expected)| actual.abs_diff(expected) <= 2)
            );
            assert!(!path.exists());
        }
    }

    fn capture_state(root: &Path) -> State {
        lively_common::JsonStorage::store(
            root.join("LivelyInfo.json"),
            &json!({"Type":1, "FileName":"index.html"}),
        )
        .unwrap();
        std::fs::write(root.join("index.html"), "<html></html>").unwrap();
        State::open(root, true).unwrap()
    }

    fn test_displays(count: i32) -> Vec<DisplayMonitor> {
        (1..=count)
            .map(|index| DisplayMonitor {
                index,
                device_id: Some(format!("virtual-{index}")),
                is_primary: index == 1,
                bounds: Rectangle::new((index - 1) * 320, 0, 320, 240),
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn tray_exit_requests_core_shutdown() {
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        let mut quit = false;
        menu(Action::Exit, &mut state, &mut quit).unwrap();
        assert!(quit);
    }

    #[test]
    fn tray_report_bug_opens_one_diagnostic_window() {
        use windows::{
            Win32::{Foundation::HWND, UI::WindowsAndMessaging::FindWindowExW},
            core::w,
        };

        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        // Another Lively on this PC can have such a window too.
        let own_windows = || {
            let mut found: Vec<HWND> = Vec::new();
            let mut last = None;
            loop {
                let class = w!("LivelyRust.Diagnostics");
                // SAFETY: looks top-level windows up by their class name; nothing is changed.
                let Ok(window) = (unsafe { FindWindowExW(None, last, class, None) }) else {
                    break;
                };
                if lively_common::platform::window_pid(window) == std::process::id() {
                    found.push(window);
                }
                last = Some(window);
            }
            found
        };
        let mut quit = false;
        menu(Action::ReportBug, &mut state, &mut quit).unwrap();
        let first = own_windows();
        assert_eq!(first.len(), 1);
        menu(Action::ReportBug, &mut state, &mut quit).unwrap();
        assert_eq!(own_windows(), first);
        assert!(!quit);
    }

    #[test]
    fn tray_pause_toggles_between_always_paused_and_automatic() {
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        let mut quit = false;
        menu(Action::TogglePause, &mut state, &mut quit).unwrap();
        assert!(state.manual_pause);
        menu(Action::TogglePause, &mut state, &mut quit).unwrap();
        assert!(!state.manual_pause);
        assert!(!quit);
    }

    #[test]
    fn tray_close_stops_all_displays_and_saves_layout() {
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        let folder = root.path().join("wallpaper");
        std::fs::create_dir(&folder).unwrap();
        lively_common::JsonStorage::store(
            folder.join("LivelyInfo.json"),
            &json!({"Type":1, "FileName":"index.html"}),
        )
        .unwrap();
        std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
        let displays = test_displays(2);
        let (sender, mut commands) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = Wallpapers::new(displays, Box::new(WindowLayer), sender);
        for index in 1..=2 {
            wallpapers
                .set(
                    &state.paths,
                    &state.settings,
                    &folder,
                    &format!("virtual-{index}"),
                    true,
                )
                .unwrap();
            assert!(commands.try_recv().unwrap().get("create").is_some());
        }
        state.wallpapers = Some(wallpapers);
        state.sync_layouts().unwrap();
        assert_eq!(state.layouts.len(), 2);

        menu(Action::Close, &mut state, &mut false).unwrap();

        assert!(state.wallpapers.unwrap().running.is_empty());
        for id in ["1", "2"] {
            let command = commands.try_recv().unwrap();
            assert_eq!(command["id"], id);
            assert_eq!(command["msg"]["Type"], 5);
        }
        let saved: Vec<WallpaperLayoutModel> =
            lively_common::JsonStorage::load(&state.paths.wallpaper_layout_path).unwrap();
        assert!(saved.is_empty());
    }

    #[test]
    // UPD-02: core-side update schedule via Glue::with_backends + Glue::handle_with + Shell's
    // real UpdateSchedule with a fake clock: 30 s initial, 30 min after error, 12 h after success.
    fn update_schedule_repeats_after_30_minutes_on_error_and_12_hours_on_success() {
        use crate::updater::{Repositories, Transport};
        use lively_common::network::Release;
        use lively_shell::{Backends, taskbar::TaskbarSystem, tray::NotificationIcon};
        use std::{cell::Cell, time::Duration};
        use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_TIMER};

        struct FakeIcon;
        impl NotificationIcon for FakeIcon {
            fn set(&mut self, _: bool, _: bool) -> std::io::Result<()> {
                Ok(())
            }
            fn balloon(&mut self, _: &str, _: &str, _: u32) -> std::io::Result<()> {
                Ok(())
            }
        }
        struct FakeTaskbar;
        impl TaskbarSystem for FakeTaskbar {
            fn apply_all(&mut self, _: taskbar::Accent) -> std::io::Result<()> {
                Ok(())
            }
            fn reset_all(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        struct FakeFeed {
            fail: Cell<bool>,
            calls: Cell<usize>,
        }
        impl Transport for FakeFeed {
            fn releases(&self, _: &str) -> anyhow::Result<Vec<Release>> {
                self.calls.set(self.calls.get() + 1);
                if self.fail.get() {
                    anyhow::bail!("simulated network failure");
                }
                Ok(vec![serde_json::from_value(json!({
                    "tag_name": "v9.0.0",
                    "prerelease": false,
                    "assets": [{
                        "name": "lively_setup_x64_full.exe",
                        "browser_download_url": "https://example.invalid/setup.exe",
                        "digest": format!("sha256:{}", "ab".repeat(32)),
                    }]
                }))?])
            }
            fn download(&self, _: &str, _: &Path) -> anyhow::Result<()> {
                panic!("scheduled check must not download")
            }
        }

        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.updater = crate::updater::Updater::new(Repositories {
            stable: Some("fixture/stable".into()),
            beta: None,
        });
        let clock = Rc::new(Cell::new(1_000u64));
        let clock_reader = clock.clone();
        let backends = Backends {
            icon: Box::new(|_, _| Ok(Box::new(FakeIcon))),
            taskbar: Box::new(FakeTaskbar),
            windows_version: (10, 0, 19045, 0),
            taskbar_conflict: None,
            windows_theme: Box::new(|| AppTheme::Dark),
            register_restart: Box::new(|_| Ok(())),
            clock: Box::new(move || Duration::from_secs(clock_reader.get())),
        };
        let mut glue = Glue::with_backends(
            &state,
            ShellConfig {
                packaged: false,
                debug_build: false,
                tray_visible: true,
                app_theme: AppTheme::Dark,
                taskbar_theme: TaskbarTheme::none,
            },
            backends,
            || {},
            || {},
        )
        .unwrap();

        let feed = FakeFeed {
            fail: Cell::new(true),
            calls: Cell::new(0),
        };
        let fire_timer = |glue: &Glue| {
            // SAFETY: sends the shell window's own UPDATE_TIMER (id 2) synchronously on this thread.
            unsafe {
                SendMessageW(
                    glue.shell().window(),
                    WM_TIMER,
                    Some(WPARAM(2)),
                    Some(LPARAM(0)),
                );
            }
        };

        // Initial check: due at 30 s, not at 29 s.
        clock.set(1_029);
        fire_timer(&glue);
        assert_eq!(glue.next_event(), None);
        clock.set(1_030);
        fire_timer(&glue);
        let event = glue.next_event().expect("initial update check due at 30 s");
        assert_eq!(event, ShellEvent::UpdateCheckDue);
        assert!(
            glue.handle_with(event, &mut state, &feed, &mut false)
                .unwrap()
        );
        assert_eq!(feed.calls.get(), 1);
        assert_eq!(state.updater.status, 4);

        // After error: repeats after 30 minutes (1800 s), not at 1799 s.
        clock.set(1_030 + 1_799);
        fire_timer(&glue);
        assert_eq!(glue.next_event(), None);
        clock.set(1_030 + 1_800);
        fire_timer(&glue);
        let event = glue.next_event().expect("retry due 30 min after error");
        assert_eq!(event, ShellEvent::UpdateCheckDue);
        feed.fail.set(false);
        assert!(
            glue.handle_with(event, &mut state, &feed, &mut false)
                .unwrap()
        );
        assert_eq!(feed.calls.get(), 2);
        assert_eq!(state.updater.status, 1);

        // After success: repeats after 12 hours (43200 s), not at 43199 s.
        let after_ok = 1_030 + 1_800;
        clock.set(after_ok + 43_199);
        fire_timer(&glue);
        assert_eq!(glue.next_event(), None);
        clock.set(after_ok + 43_200);
        fire_timer(&glue);
        let event = glue.next_event().expect("repeat due 12 h after success");
        assert_eq!(event, ShellEvent::UpdateCheckDue);
        assert!(
            glue.handle_with(event, &mut state, &feed, &mut false)
                .unwrap()
        );
        assert_eq!(feed.calls.get(), 3);
        glue.shutdown();
    }
}
