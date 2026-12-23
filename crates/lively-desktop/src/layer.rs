//! Explicit desktop attachment. Construction only reads Explorer's tree.
use crate::{
    contract::*,
    display::{same_display, virtual_bounds},
};
use lively_models::{DisplayIdentificationMode, DisplayMonitor, Rectangle, WallpaperArrangement};
use windows::{
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::{PCWSTR, w},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerSelection {
    pub parent: usize,
    pub insert_after: Option<usize>,
    pub layered: bool,
}
/// Tree is supplied by a collector or a fake in tests. Classic WorkerW is the
/// sibling after the window containing DefView; raised WorkerW is under Progman.
pub fn select_layer(
    progman: usize,
    worker: usize,
    defview: usize,
    raised: bool,
    worker_parent: bool,
) -> Result<LayerSelection, LayerError> {
    if progman == 0 || worker == 0 || defview == 0 {
        return Err(LayerError::NoDesktopLayer);
    }
    Ok(if raised && !worker_parent {
        LayerSelection {
            parent: progman,
            insert_after: Some(defview),
            layered: true,
        }
    } else {
        LayerSelection {
            parent: worker,
            insert_after: None,
            layered: false,
        }
    })
}
pub fn placement(
    display: &DisplayMonitor,
    displays: &[DisplayMonitor],
    arrangement: WallpaperArrangement,
) -> Result<Rectangle, LayerError> {
    let current = displays
        .iter()
        .find(|d| same_display(display, d, DisplayIdentificationMode::deviceId))
        .ok_or(LayerError::ScreenNotFound)?;
    if arrangement == WallpaperArrangement::span {
        virtual_bounds(displays).ok_or(LayerError::ScreenNotFound)
    } else {
        Ok(current.bounds)
    }
}
/// The message that makes Progman create a WorkerW behind the icons.
const SPAWN_WORKER: u32 = 0x052c;

/// Sends `0x052C` (wParam `0xD`, lParam `1`) to Progman with a one second
/// timeout (`SetupDesktopLayer`). As there, the answer is not looked at: a busy Explorer
/// may have made the WorkerW before, and `find_worker` tells whether there is one.
pub(crate) fn request_worker(progman: HWND) {
    // SAFETY: Only Explorer's scalar WorkerW creation message, with a bounded timeout.
    unsafe {
        SendMessageTimeoutW(
            progman,
            SPAWN_WORKER,
            WPARAM(0xd),
            LPARAM(1),
            SMTO_NORMAL,
            1000,
            None,
        );
    }
}

/// The raised desktop (Windows 11 24H2) has no GDI content for Progman.
pub(crate) fn is_raised(progman: HWND) -> bool {
    lively_common::platform::extended_style(progman) & WS_EX_NOREDIRECTIONBITMAP.0 as isize != 0
}

/// Reports whether Windows High Contrast mode is active (`DESK-17`).
pub fn is_high_contrast() -> bool {
    use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    let mut hc = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: Read-only query of Windows High Contrast state into a sized HIGHCONTRASTW struct.
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some((&mut hc as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && (hc.dwFlags.0 & HCF_HIGHCONTRASTON.0) != 0
    }
}

/// Raised: the WorkerW child of Progman. Classic: the WorkerW that follows the
/// window containing the shell view (`host`).
pub(crate) fn find_worker(progman: HWND, host: HWND, raised: bool) -> Result<HWND, LayerError> {
    // SAFETY: Read-only discovery of Explorer-owned sibling/child windows.
    unsafe {
        if raised {
            FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null())
                .map_err(|_| LayerError::NoDesktopLayer)
        } else {
            lively_common::platform::desktop::classic_worker_w(host)
                .map_err(|_| LayerError::NoDesktopLayer)
        }
    }
}

fn error(call: &'static str, e: windows::core::Error) -> LayerError {
    LayerError::Win32 {
        call,
        code: e.code().0,
    }
}
pub struct WinDesktopLayer {
    progman: HWND,
    worker: HWND,
    view: HWND,
    raised: bool,
    worker_parent: bool,
    pub displays: Vec<DisplayMonitor>,
    surfaces: Vec<WallpaperSurface>,
    watch: crate::events::WorkerSubscription<crate::events::WorkerWatch>,
    watch_target: Option<(HWND, u32)>,
}
impl WinDesktopLayer {
    /// A layer over windows the caller made, so tests can run the real window
    /// calls without touching Explorer or the user's desktop.
    #[cfg(any(test, feature = "test-windows"))]
    pub fn over_windows(
        windows: [HWND; 3],
        raised: bool,
        worker_parent: bool,
        displays: Vec<DisplayMonitor>,
    ) -> Self {
        let [progman, worker, view] = windows;
        Self {
            progman,
            worker,
            view,
            raised,
            worker_parent,
            displays,
            surfaces: Vec::new(),
            watch: Default::default(),
            watch_target: None,
        }
    }

    /// Whether the WorkerW is still a window. Explorer can destroy it while the
    /// session is locked (`WinDesktopCore.cs:1141`); a null handle counts as valid, as there.
    pub fn worker_is_valid(&self) -> bool {
        // SAFETY: Read-only validation of a borrowed WorkerW handle.
        self.worker.is_invalid() || unsafe { IsWindow(Some(self.worker)) }.as_bool()
    }

    /// Handle of the WorkerW currently watched for destruction, if any.
    pub fn watched_worker(&self) -> Option<usize> {
        self.watch.window()
    }

    pub fn refresh_desktop(&self) -> Result<(), LayerError> {
        if self.raised {
            return Ok(());
        }
        // SAFETY: Explicit desktop detach refreshes the existing system wallpaper;
        // no image path is supplied. Never invoked by the automated test suite.
        unsafe {
            SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, None, SPIF_UPDATEINIFILE)
                .map_err(|e| error("RefreshDesktop", e))
        }
    }
    /// Installs a destruction hook. Every successful rebuild installs a new
    /// hook before releasing the old registration (upstream missed this step).
    pub fn watch_explorer(&mut self, target: HWND, message: u32) -> Result<(), LayerError> {
        self.watch
            .bind(self.worker.0 as usize, |worker| {
                crate::events::WorkerWatch::register(HWND(worker as *mut _), target, message)
            })
            .map_err(|e| error("SetWinEventHook", e))?;
        self.watch_target = Some((target, message));
        Ok(())
    }
    /// Invoke on the core thread after a WorkerW-destruction notification.
    /// Only reports LayerReset after every surface selected for reattachment has been attempted.
    pub fn rebuild(&mut self, arrangement: WallpaperArrangement, reattach: bool) -> DesktopEvent {
        let surfaces = if reattach {
            self.surfaces.clone()
        } else {
            Vec::new()
        };
        let Ok(mut next) = Self::initialize(self.displays.clone(), self.worker_parent) else {
            return DesktopEvent::LayerReset {
                lost: surfaces.iter().map(|s| s.id).collect(),
            };
        };
        let mut lost = Vec::new();
        if let Some((target, message)) = self.watch_target
            && next.watch_explorer(target, message).is_err()
        {
            return DesktopEvent::LayerReset {
                lost: surfaces.iter().map(|s| s.id).collect(),
            };
        }
        for surface in surfaces {
            let id = surface.id;
            if next.attach(surface, arrangement).is_err() {
                lost.push(id);
            }
        }
        *self = next;
        DesktopEvent::LayerReset { lost }
    }
    /// Explicitly creates the WorkerW layer. Never called by ordinary tests.
    pub fn initialize(
        displays: Vec<DisplayMonitor>,
        worker_parent: bool,
    ) -> Result<Self, LayerError> {
        let progman =
            lively_common::platform::desktop::progman().map_err(|_| LayerError::NoDesktopLayer)?;
        request_worker(progman);
        let (host, view) = lively_common::platform::desktop::desktop_shell_view()
            .map_err(|_| LayerError::NoDesktopLayer)?;
        let raised = is_raised(progman);
        let worker = find_worker(progman, host, raised)?;
        Ok(Self {
            progman,
            worker,
            view,
            raised,
            worker_parent,
            displays,
            surfaces: Vec::new(),
            watch: Default::default(),
            watch_target: None,
        })
    }
    fn position(
        &self,
        surface: &WallpaperSurface,
        arrangement: WallpaperArrangement,
    ) -> Result<(), LayerError> {
        // SAFETY: Read-only validation of a borrowed wallpaper HWND.
        if !unsafe { IsWindow(Some(surface.window)) }.as_bool() {
            return Err(LayerError::WindowGone);
        }
        let selection = select_layer(
            self.progman.0 as usize,
            self.worker.0 as usize,
            self.view.0 as usize,
            self.raised,
            self.worker_parent,
        )?;
        let area = placement(&surface.display, &self.displays, arrangement)?;
        if selection.layered {
            lively_common::platform::add_style(surface.window, GWL_STYLE, WS_CHILD.0 as isize)
                .map_err(|_| LayerError::WindowGone)?;
            lively_common::platform::set_transparency(surface.window, 255)
                .map_err(|_| LayerError::WindowGone)?;
        }
        let parent = HWND(selection.parent as *mut _);
        lively_common::platform::set_parent(surface.window, Some(parent))
            .map_err(|_| LayerError::WindowGone)?;
        // The parent covers the whole virtual screen, so its corner is that of the display
        // list (`WinDesktopCore.cs:799-805`). Its window is not asked: after a display
        // change Explorer moves it later than this runs, and would take the wallpapers along.
        let origin = virtual_bounds(&self.displays).ok_or(LayerError::ScreenNotFound)?;
        // SAFETY: The caller explicitly requested placement of this wallpaper window.
        unsafe {
            SetWindowPos(
                surface.window,
                selection.insert_after.map(|h| HWND(h as *mut _)),
                area.x - origin.x,
                area.y - origin.y,
                area.width,
                area.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
            .map_err(|e| error("SetWindowPos", e))?;
        }
        if selection.layered {
            // SAFETY: Explicit raised-desktop placement keeps WorkerW behind wallpaper and icons.
            unsafe {
                SetWindowPos(
                    self.worker,
                    Some(HWND_BOTTOM),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )
                .map_err(|e| error("EnsureWorkerWZOrder", e))?;
            }
        }
        Ok(())
    }
}
impl DesktopLayer for WinDesktopLayer {
    fn attach(
        &mut self,
        surface: WallpaperSurface,
        arrangement: WallpaperArrangement,
    ) -> Result<(), LayerError> {
        self.position(&surface, arrangement)?;
        self.surfaces.retain(|s| s.id != surface.id);
        self.surfaces.push(surface);
        Ok(())
    }
    fn detach(&mut self, id: WallpaperId) {
        if let Some(i) = self.surfaces.iter().position(|s| s.id == id) {
            let surface = self.surfaces.remove(i);
            let _ = lively_common::platform::set_parent(surface.window, None);
            let _ = self.refresh_desktop();
        }
    }
    fn relayout(&mut self, arrangement: WallpaperArrangement) -> Result<(), LayerError> {
        for surface in &self.surfaces {
            self.position(surface, arrangement)?;
        }
        Ok(())
    }
}

/// Pure Explorer event ordering. A repeated TaskbarCreated from the same PID
/// (for example on DPI change) must not trigger a reset.
#[derive(Default)]
pub struct ExplorerEvents {
    pid: Option<u32>,
    last_crash: Option<std::time::Duration>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExplorerAction {
    Rebuild,
    Unstable,
}
impl ExplorerEvents {
    pub fn taskbar_created(
        &mut self,
        pid: u32,
        now: std::time::Duration,
        timeout: std::time::Duration,
    ) -> Vec<ExplorerAction> {
        if self.pid.replace(pid).is_none_or(|old| old == pid) {
            return Vec::new();
        }
        let unstable = self
            .last_crash
            .is_some_and(|last| now.saturating_sub(last) <= timeout);
        self.last_crash = Some(now);
        if unstable {
            vec![ExplorerAction::Unstable, ExplorerAction::Rebuild]
        } else {
            vec![ExplorerAction::Rebuild]
        }
    }
}
