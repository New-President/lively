//! Taskbar theming policy, independent of the real desktop. The owner drives the
//! 500 ms re-apply timer from [`Taskbar::interval`].
//! Upstream: `src/Lively/Lively/Services/TranslucentTBService.cs`.
use std::{io, path::Path, time::Duration};

use lively_models::{TaskbarTheme, WallpaperArrangement};

pub const REAPPLY: Duration = Duration::from_millis(500);

/// `ACCENT_POLICY`; `gradient` is AABBGGRR.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Accent {
    pub state: u32,
    pub flags: u32,
    pub gradient: u32,
    pub animation: u32,
}

const TRANSPARENT_GRADIENT: u32 = 2;
const BLUR_BEHIND: u32 = 3;
const FLUENT: u32 = 4;

/// Windows builds older than 10.0.22621.1343, as `(major, minor, build, revision)`.
pub fn supported(version: (u32, u32, u32, u32)) -> bool {
    version < (10, 0, 22621, 1343)
}

pub trait ConflictProbe {
    fn translucent_tb_mutex(&self) -> io::Result<bool>;
    fn taskbar_x_process(&self) -> io::Result<bool>;
}

/// The other taskbar tool that is running, if any. A probe that fails counts as
/// not found, as upstream.
pub fn incompatible(probe: &impl ConflictProbe) -> Option<&'static str> {
    let found = |result: io::Result<bool>| {
        result
            .inspect_err(|error| tracing::warn!(%error, "taskbar conflict probe failed"))
            .unwrap_or(false)
    };
    if found(probe.translucent_tb_mutex()) {
        Some("TranslucentTB")
    } else if found(probe.taskbar_x_process()) {
        Some("TaskbarX")
    } else {
        None
    }
}

/// The only way the taskbar is changed. `native::taskbar::WinTaskbars` is real.
pub trait TaskbarSystem {
    /// Apply to the primary and every secondary taskbar.
    fn apply_all(&mut self, accent: Accent) -> io::Result<()>;
    /// Ask every taskbar to draw itself normally again.
    fn reset_all(&mut self) -> io::Result<()>;
}

impl<T: TaskbarSystem + ?Sized> TaskbarSystem for Box<T> {
    fn apply_all(&mut self, accent: Accent) -> io::Result<()> {
        (**self).apply_all(accent)
    }
    fn reset_all(&mut self) -> io::Result<()> {
        (**self).reset_all()
    }
}

/// The service. Dropping it restores the taskbar.
pub struct Taskbar<S: TaskbarSystem> {
    system: S,
    allowed: bool,
    running: bool,
    theme: TaskbarTheme,
    color: [u8; 3],
    policy: Accent,
}

impl<S: TaskbarSystem> Taskbar<S> {
    /// `conflict` comes from [`incompatible`] at process start and disables the
    /// service for the whole run.
    pub fn new(system: S, version: (u32, u32, u32, u32), conflict: Option<&str>) -> Self {
        if let Some(program) = conflict {
            tracing::info!("taskbar theming disabled, incompatible program found: {program}");
        }
        Self {
            system,
            allowed: supported(version) && conflict.is_none(),
            running: false,
            theme: TaskbarTheme::none,
            color: [0; 3],
            policy: Accent::default(),
        }
    }

    /// `Some` while [`Self::tick`] has to be called periodically.
    pub fn interval(&self) -> Option<Duration> {
        self.running.then_some(REAPPLY)
    }

    pub fn policy(&self) -> Accent {
        self.policy
    }

    /// Apply the `SystemTaskbarTheme` setting; `none` stops the service.
    pub fn start(&mut self, theme: TaskbarTheme) -> io::Result<()> {
        if !self.allowed {
            return Ok(());
        }
        // Remembered for `none` too, so a late screenshot colour cannot restart
        // a service the user switched off (upstream's `Stop` keeps the theme).
        self.theme = theme;
        if theme == TaskbarTheme::none {
            return self.stop();
        }
        self.running = false;
        let new = |state, gradient| Accent {
            state,
            gradient,
            ..Default::default()
        };
        match theme {
            TaskbarTheme::clear => self.policy = new(TRANSPARENT_GRADIENT, 0x00FF_FFFF),
            TaskbarTheme::blur => self.policy = new(BLUR_BEHIND, 0),
            TaskbarTheme::fluent => self.policy = new(FLUENT, 0x0A00_0000),
            TaskbarTheme::wallpaper => {
                self.policy = new(TRANSPARENT_GRADIENT, pack(200, self.color));
            }
            TaskbarTheme::wallpaperFluent => self.policy = new(FLUENT, pack(125, self.color)),
            // `color` is not implemented upstream: the previous accent stays.
            _ => {}
        }
        self.system.reset_all()?;
        self.running = true;
        tracing::info!(theme = theme.0, "taskbar theme service started");
        Ok(())
    }

    /// The average colour of a new wallpaper screenshot.
    pub fn set_color(&mut self, color: [u8; 3]) -> io::Result<()> {
        self.color = color;
        self.start(self.theme)
    }

    /// Re-apply. A failure stops the service.
    pub fn tick(&mut self) -> io::Result<()> {
        if self.running
            && let Err(error) = self.system.apply_all(self.policy)
        {
            tracing::error!(%error, "failed to apply the taskbar accent, stopping");
            let _ = self.stop();
            return Err(error);
        }
        Ok(())
    }

    /// The session was unlocked: reset so the next tick applies cleanly.
    pub fn unlocked(&mut self) -> io::Result<()> {
        if self.running {
            self.system.reset_all()?;
        }
        Ok(())
    }

    pub fn stop(&mut self) -> io::Result<()> {
        if self.running {
            self.running = false;
            self.system.reset_all()?;
            tracing::info!("taskbar theme service stopped");
        }
        Ok(())
    }
}

impl<S: TaskbarSystem> Drop for Taskbar<S> {
    fn drop(&mut self) {
        if let Err(error) = self.stop() {
            tracing::error!(%error, "failed to restore the taskbar");
        }
    }
}

pub fn pack(alpha: u8, rgb: [u8; 3]) -> u32 {
    u32::from_le_bytes([rgb[0], rgb[1], rgb[2], alpha])
}

/// Whether a newly loaded wallpaper should recolour the taskbar
/// (`WinDesktopCore.SetDesktopPictureOrLockscreen`).
pub fn needs_accent(
    theme: TaskbarTheme,
    multiple_monitors: bool,
    arrangement: WallpaperArrangement,
    on_primary: bool,
) -> bool {
    (theme == TaskbarTheme::wallpaper || theme == TaskbarTheme::wallpaperFluent)
        && (!multiple_monitors || arrangement == WallpaperArrangement::span || on_primary)
}

/// Mean of the stored sRGB values: the image scaled to one pixel.
pub fn average_rgb(pixels: impl IntoIterator<Item = [u8; 3]>) -> Option<[u8; 3]> {
    let mut sum = [0u64; 3];
    let mut count = 0u64;
    for pixel in pixels {
        for (total, value) in sum.iter_mut().zip(pixel) {
            *total += u64::from(value);
        }
        count += 1;
    }
    (count > 0).then(|| sum.map(|total| ((total + count / 2) / count) as u8))
}

/// Average colour of a screenshot. Decodes the whole image; safe to call on a
/// worker thread.
pub fn average_image(path: &Path) -> io::Result<[u8; 3]> {
    // From memory: decoding from a file would build a second copy of the decoders into the core.
    let image = image::load_from_memory(&std::fs::read(path)?)
        .map_err(io::Error::other)?
        .into_rgb8();
    average_rgb(image.pixels().map(|pixel| pixel.0))
        .ok_or_else(|| io::Error::other("empty screenshot"))
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use super::*;

    const WINDOWS_10: (u32, u32, u32, u32) = (10, 0, 19045, 0);

    /// `None` is a reset.
    #[derive(Clone, Default)]
    struct Fake {
        calls: Rc<RefCell<Vec<Option<Accent>>>>,
        fail: bool,
    }

    impl TaskbarSystem for Fake {
        fn apply_all(&mut self, accent: Accent) -> io::Result<()> {
            self.calls.borrow_mut().push(Some(accent));
            if self.fail {
                Err(io::Error::other("injected"))
            } else {
                Ok(())
            }
        }
        fn reset_all(&mut self) -> io::Result<()> {
            self.calls.borrow_mut().push(None);
            Ok(())
        }
    }

    fn running(theme: TaskbarTheme) -> (Fake, Taskbar<Fake>) {
        let fake = Fake::default();
        let mut taskbar = Taskbar::new(fake.clone(), WINDOWS_10, None);
        taskbar.start(theme).unwrap();
        (fake, taskbar)
    }

    fn applied(theme: TaskbarTheme) -> (u32, u32) {
        let (fake, mut taskbar) = running(theme);
        taskbar.tick().unwrap();
        let accent = fake.calls.borrow().last().unwrap().unwrap();
        (accent.state, accent.gradient)
    }

    #[test]
    fn version_gate_is_at_22621_1343() {
        assert!(supported((10, 0, 22621, 1342)));
        assert!(!supported((10, 0, 22621, 1343)));
        assert!(!supported((10, 0, 26100, 0)));
        let fake = Fake::default();
        let mut taskbar = Taskbar::new(fake.clone(), (10, 0, 22631, 0), None);
        taskbar.start(TaskbarTheme::clear).unwrap();
        taskbar.set_color([1, 2, 3]).unwrap();
        assert_eq!(taskbar.interval(), None);
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn clear_is_fully_transparent() {
        assert_eq!(applied(TaskbarTheme::clear), (2, 0x00FF_FFFF));
    }

    #[test]
    fn blur_uses_blur_behind() {
        assert_eq!(applied(TaskbarTheme::blur), (3, 0));
    }

    #[test]
    fn fluent_is_acrylic() {
        assert_eq!(applied(TaskbarTheme::fluent), (4, 0x0A00_0000));
    }

    #[test]
    fn color_keeps_the_previous_accent() {
        let (_, mut taskbar) = running(TaskbarTheme::blur);
        let before = taskbar.policy();
        taskbar.start(TaskbarTheme::color).unwrap();
        assert_eq!(taskbar.policy(), before);
        assert_eq!(taskbar.interval(), Some(REAPPLY));
        assert_eq!(applied(TaskbarTheme::color), (0, 0));
    }

    #[test]
    fn wallpaper_themes_tint_with_the_screenshot_colour() {
        let (_, mut taskbar) = running(TaskbarTheme::wallpaper);
        taskbar.set_color([0x0A, 0x14, 0x1E]).unwrap();
        assert_eq!(taskbar.policy().state, 2);
        assert_eq!(taskbar.policy().gradient, 0xC81E_140A);
        taskbar.start(TaskbarTheme::wallpaperFluent).unwrap();
        assert_eq!(taskbar.policy().state, 4);
        assert_eq!(taskbar.policy().gradient, 0x7D1E_140A);
    }

    #[test]
    fn timer_runs_only_while_a_theme_is_active() {
        let fake = Fake::default();
        let mut taskbar = Taskbar::new(fake.clone(), WINDOWS_10, None);
        assert_eq!(taskbar.interval(), None);
        taskbar.start(TaskbarTheme::none).unwrap();
        assert!(fake.calls.borrow().is_empty());
        taskbar.start(TaskbarTheme::clear).unwrap();
        assert_eq!(taskbar.interval(), Some(Duration::from_millis(500)));
        taskbar.start(TaskbarTheme::none).unwrap();
        assert_eq!(taskbar.interval(), None);
        // Reset on start, reset on stop.
        assert_eq!(*fake.calls.borrow(), [None, None]);
    }

    #[test]
    fn a_colour_after_none_does_not_restart_the_service() {
        let (fake, mut taskbar) = running(TaskbarTheme::wallpaper);
        taskbar.start(TaskbarTheme::none).unwrap();
        fake.calls.borrow_mut().clear();
        taskbar.set_color([1, 2, 3]).unwrap();
        assert_eq!(taskbar.interval(), None);
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn unlock_and_drop_reset_the_taskbar() {
        let (fake, mut taskbar) = running(TaskbarTheme::clear);
        fake.calls.borrow_mut().clear();
        taskbar.unlocked().unwrap();
        drop(taskbar);
        assert_eq!(*fake.calls.borrow(), [None, None]);
    }

    #[test]
    fn a_failed_apply_stops_the_service() {
        let fake = Fake {
            fail: true,
            ..Default::default()
        };
        let mut taskbar = Taskbar::new(fake.clone(), WINDOWS_10, None);
        taskbar.start(TaskbarTheme::clear).unwrap();
        let root = tempfile::tempdir().unwrap();
        let log = crate::logging::RunLog::open(root.path(), "20000101_000000").unwrap();
        tracing::dispatcher::with_default(&log.dispatch(), || {
            assert!(taskbar.tick().is_err());
        });
        let entry = std::fs::read_to_string(log.path()).unwrap();
        assert!(entry.contains("|ERROR|"));
        assert!(entry.contains("failed to apply the taskbar accent, stopping error=injected"));
        assert_eq!(taskbar.interval(), None);
        assert_eq!(fake.calls.borrow().last(), Some(&None));
        taskbar.tick().unwrap();
        assert_eq!(fake.calls.borrow().len(), 3);
    }

    struct Probe(io::Result<bool>, bool);

    impl ConflictProbe for Probe {
        fn translucent_tb_mutex(&self) -> io::Result<bool> {
            match &self.0 {
                Ok(found) => Ok(*found),
                Err(error) => Err(error.kind().into()),
            }
        }
        fn taskbar_x_process(&self) -> io::Result<bool> {
            Ok(self.1)
        }
    }

    #[test]
    fn another_taskbar_tool_disables_the_service() {
        assert_eq!(incompatible(&Probe(Ok(false), false)), None);
        assert_eq!(incompatible(&Probe(Ok(true), false)), Some("TranslucentTB"));
        let denied = Err(io::ErrorKind::PermissionDenied.into());
        assert_eq!(incompatible(&Probe(denied, true)), Some("TaskbarX"));
        let fake = Fake::default();
        let mut taskbar = Taskbar::new(fake.clone(), WINDOWS_10, Some("TaskbarX"));
        taskbar.start(TaskbarTheme::blur).unwrap();
        assert_eq!(taskbar.interval(), None);
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn only_the_primary_or_a_spanned_wallpaper_gives_the_colour() {
        use WallpaperArrangement as A;
        let theme = TaskbarTheme::wallpaper;
        assert!(needs_accent(theme, false, A::per, false));
        assert!(needs_accent(theme, true, A::span, false));
        assert!(needs_accent(theme, true, A::per, true));
        assert!(!needs_accent(theme, true, A::per, false));
        assert!(!needs_accent(TaskbarTheme::fluent, false, A::per, true));
    }

    #[test]
    fn average_colour_is_the_mean_of_the_image() {
        assert_eq!(average_rgb([[255, 0, 0], [0, 0, 255]]), Some([128, 0, 128]));
        assert_eq!(average_rgb([]), None);
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("shot.png");
        image::RgbImage::from_raw(2, 1, vec![200, 100, 0, 100, 200, 50])
            .unwrap()
            .save(&path)
            .unwrap();
        assert_eq!(average_image(&path).unwrap(), [150, 150, 25]);
        assert!(average_image(&root.path().join("missing.png")).is_err());
    }
}
