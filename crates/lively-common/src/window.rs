//! Reusable tile coverage, separated from Win32 enumeration.
use lively_models::Rectangle;
/// A window snapshot. Collect once per policy pass and share across displays.
#[derive(Debug, Clone, Copy)]
pub struct WindowSnapshot {
    pub bounds: Rectangle,
    pub maximized: bool,
}
/// Intersection area divided by target area, using wide arithmetic.
pub fn is_window_covering_target(window: Rectangle, target: Rectangle, threshold: f64) -> bool {
    if target.width <= 0
        || target.height <= 0
        || window.width <= 0
        || window.height <= 0
        || !threshold.is_finite()
    {
        return false;
    }
    let w = (window.right().min(target.right()) - i64::from(window.x.max(target.x))).max(0);
    let h = (window.bottom().min(target.bottom()) - i64::from(window.y.max(target.y))).max(0);
    (w as f64 * h as f64) / (f64::from(target.width) * f64::from(target.height)) >= threshold
}
/// Match upstream's maximized-window shortcut and 95% area check.
pub fn is_display_covered_by_any_window(
    windows: &[WindowSnapshot],
    screen: Rectangle,
    threshold: f64,
) -> bool {
    windows
        .iter()
        .any(|w| w.maximized || is_window_covering_target(w.bounds, screen, threshold))
}
/// Persistent scratch buffer. At a fixed display/tile size, checks allocate nothing.
#[derive(Default, Debug)]
pub struct CoverageGrid {
    marks: Vec<u32>,
    epoch: u32,
}
impl CoverageGrid {
    /// Number of allocated tile slots, useful for verifying reuse.
    pub fn capacity(&self) -> usize {
        self.marks.capacity()
    }
    /// Threshold is the allowed fraction of uncovered tiles (upstream default .05).
    /// Tiles intersecting any window count as covered. Out-of-display windows do not.
    pub fn is_display_covered_by_window_grid(
        &mut self,
        windows: &[WindowSnapshot],
        screen: Rectangle,
        tile_size: i32,
        threshold: f64,
    ) -> bool {
        if windows.is_empty()
            || screen.width <= 0
            || screen.height <= 0
            || tile_size <= 0
            || !(0.0..=1.0).contains(&threshold)
        {
            return false;
        }
        if windows.iter().any(|w| w.maximized) {
            return true;
        }
        let tile = i64::from(tile_size);
        let cols = ((i64::from(screen.width) + tile - 1) / tile) as usize;
        let rows = ((i64::from(screen.height) + tile - 1) / tile) as usize;
        let Some(total) = cols.checked_mul(rows) else {
            return false;
        };
        if self.marks.len() < total {
            self.marks.resize(total, 0)
        }
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.marks.fill(0);
            self.epoch = 1
        }
        let mut covered = 0;
        for window in windows {
            let r = window.bounds;
            if is_window_covering_target(r, screen, 0.95) {
                return true;
            }
            if r.width <= 0 || r.height <= 0 {
                continue;
            }
            let left = i64::from(r.x.max(screen.x));
            let top = i64::from(r.y.max(screen.y));
            let right = r.right().min(screen.right());
            let bottom = r.bottom().min(screen.bottom());
            if right <= left || bottom <= top {
                continue;
            }
            let xs = ((left - i64::from(screen.x)) / tile) as usize;
            let xe = ((right - i64::from(screen.x) - 1) / tile) as usize;
            let ys = ((top - i64::from(screen.y)) / tile) as usize;
            let ye = ((bottom - i64::from(screen.y) - 1) / tile) as usize;
            for y in ys..=ye {
                for x in xs..=xe {
                    let mark = &mut self.marks[y * cols + x];
                    if *mark != self.epoch {
                        *mark = self.epoch;
                        covered += 1;
                    }
                }
                // Checking once per row preserves the result and avoids a division per tile.
                if covered > 0 && (total - covered) as f64 / total as f64 <= threshold {
                    return true;
                }
            }
        }
        false
    }
}
/// Desktop/shell classes excluded by upstream's playback policy.
pub const DESKTOP_CLASS_EXCLUSIONS: &[&str] = &[
    "WorkerW",
    "Progman",
    "Windows.UI.Core.CoreWindow",
    "MultitaskingViewFrame",
    "XamlExplorerHostIslandWindow",
    "WindowsDashboard",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "RainmeterMeterWindow",
    "_cls_desk_",
];
/// Match upstream shell/desktop class exclusions without allocating.
pub fn is_excluded_desktop_class(class: &str) -> bool {
    DESKTOP_CLASS_EXCLUSIONS
        .iter()
        .any(|c| c.eq_ignore_ascii_case(class))
}
/// Pack signed mouse coordinates without overflowing on negative monitors.
pub fn mouse_lparam(x: i32, y: i32) -> isize {
    ((x as u16 as u32) | ((y as u16 as u32) << 16)) as isize
}
/// Pack scan code and key transition flags for a forwarded keyboard message. Upstream marks every
/// key as extended; pages then get an empty `KeyboardEvent.code` for letters.
pub fn keyboard_lparam(scan_code: u8, extended: bool, pressed: bool) -> isize {
    let base = 1u32 | ((scan_code as u32) << 16) | (u32::from(extended) << 24);
    (base | if pressed { 0 } else { 3 << 30 }) as isize
}
/// Translate global mouse coordinates into display- or span-local coordinates.
pub fn mouse_local(x: i32, y: i32, display: Rectangle) -> (i32, i32) {
    (x.saturating_sub(display.x), y.saturating_sub(display.y))
}

/// Pure visibility inputs captured once from a borrowed HWND.
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowAttributes {
    pub visible: bool,
    pub cloaked: bool,
    pub layered: bool,
    pub transparent: bool,
    pub minimized: bool,
    pub tool_window: bool,
    pub no_activate: bool,
    pub app_window: bool,
    pub titled: bool,
    pub top_level: bool,
    pub has_rectangle: bool,
}
/// Apply the upstream top-level-window predicate without any platform calls.
pub fn is_visible_window(a: WindowAttributes) -> bool {
    a.visible
        && !a.cloaked
        && !a.layered
        && !a.transparent
        && !a.minimized
        && !a.tool_window
        && (!a.no_activate || a.app_window)
        && a.titled
        && a.top_level
        && a.has_rectangle
}
