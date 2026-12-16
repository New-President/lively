//! The boundary between `lively-desktop` and `lively-core`.
//!
//! Threading: the core has one main thread with a Win32 message loop. Every
//! function and callback here runs on that thread unless its docs say otherwise.
//! Callbacks must return quickly and must not pump messages.
//!
//! Changes to this file go through the orchestrator.

use lively_models::{DisplayMonitor, WallpaperArrangement, WallpaperType};
use windows::Win32::Foundation::HWND;

/// Identifies one running wallpaper for the life of the core process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WallpaperId(pub u64);

/// What the desktop side needs to know about a running wallpaper.
#[derive(Clone, Debug)]
pub struct WallpaperSurface {
    pub id: WallpaperId,
    /// Window placed on the desktop layer.
    pub window: HWND,
    /// Window that receives forwarded input. `None` when the type takes no input.
    pub input: Option<HWND>,
    pub category: WallpaperType,
    pub display: DisplayMonitor,
    /// Process that owns `window`, or `None` when the core owns it.
    pub pid: Option<u32>,
}

/// What a playback rule asks for. The core applies it to the player.
#[derive(Clone, Debug, PartialEq)]
pub enum PlaybackCommand {
    Pause(Target),
    Play(Target),
    /// Volume 0 to 100, already combined with the audio rules.
    Volume(Target, i32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    All,
    Display(DisplayMonitor),
}

/// Things that happen to the desktop and that the core must react to.
#[derive(Clone, Debug)]
pub enum DesktopEvent {
    /// Monitors were added, removed, moved, resized or changed DPI.
    DisplaysChanged,
    /// The desktop layer was rebuilt; surfaces were re-attached where possible.
    /// `lost` lists wallpapers that the core must restart.
    LayerReset { lost: Vec<WallpaperId> },
    /// Explorer restarted more often than `TaskbarCrashTimeOutDelay` allows.
    ExplorerUnstable,
}

/// Implemented by `lively-desktop`, used by `lively-core`.
pub trait DesktopLayer {
    /// Puts the surface behind the icons, sized for `arrangement`.
    fn attach(
        &mut self,
        surface: WallpaperSurface,
        arrangement: WallpaperArrangement,
    ) -> Result<(), LayerError>;
    /// Forgets the surface and repaints what it covered. Does not close its window.
    fn detach(&mut self, id: WallpaperId);
    /// Re-applies position and size after displays or the arrangement changed.
    fn relayout(&mut self, arrangement: WallpaperArrangement) -> Result<(), LayerError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayerError {
    /// No usable WorkerW or Progman window (upstream: `WorkerWException`).
    NoDesktopLayer,
    ScreenNotFound,
    WindowGone,
    Win32 {
        call: &'static str,
        code: i32,
    },
}

impl std::fmt::Display for LayerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoDesktopLayer => f.write_str("the desktop layer window was not found"),
            Self::ScreenNotFound => f.write_str("the display was not found"),
            Self::WindowGone => f.write_str("the wallpaper window no longer exists"),
            Self::Win32 { call, code } => write!(f, "{call} failed with error {code:#x}"),
        }
    }
}
impl std::error::Error for LayerError {}
