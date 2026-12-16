//! Upstream UI-owned settings side effects. Native desktop access is injectable.
use crate::UiError;
use lively_ipc::{WinDesktopCoreClient, desktop};
use lively_models::SettingsModel;
use std::future::Future;

pub fn restart_categories(key: &str) -> &'static [i32] {
    match key {
        "WallpaperScaling" => &[7, 11, 10, 8],
        "VideoPlayer" => &[7, 11, 10],
        "VideoPlayerHwAccel" | "VideoTargetColorSpaceMode" => &[7, 10, 8],
        "GifPlayer" => &[8, 11],
        "WebBrowser" => &[1, 2, 3, 10],
        // The restart button after a change to the visualiser device.
        "MusicWallpapers" => &[1, 2],
        _ => &[],
    }
}
pub trait WallpaperEffects {
    fn running(
        &mut self,
    ) -> impl Future<Output = Result<Vec<desktop::GetWallpapersResponse>, UiError>>;
    fn close_category(&mut self, category: i32) -> impl Future<Output = Result<(), UiError>>;
    fn close_all(&mut self) -> impl Future<Output = Result<(), UiError>>;
    fn set(
        &mut self,
        wallpaper: String,
        display: String,
    ) -> impl Future<Output = Result<(), UiError>>;
}
pub struct RpcEffects<'a>(pub &'a mut WinDesktopCoreClient<tonic::transport::Channel>);
impl WallpaperEffects for RpcEffects<'_> {
    async fn running(&mut self) -> Result<Vec<desktop::GetWallpapersResponse>, UiError> {
        let mut stream = self
            .0
            .get_wallpapers(())
            .await
            .map_err(rpc_error)?
            .into_inner();
        let mut result = Vec::new();
        while let Some(item) = stream.message().await.map_err(rpc_error)? {
            result.push(item);
        }
        Ok(result)
    }
    async fn close_category(&mut self, category: i32) -> Result<(), UiError> {
        self.0
            .close_wallpaper_category(desktop::CloseWallpaperCategoryRequest {
                category,
                ..Default::default()
            })
            .await
            .map_err(rpc_error)?;
        Ok(())
    }
    async fn close_all(&mut self) -> Result<(), UiError> {
        self.0
            .close_all_wallpapers(desktop::CloseAllWallpapersRequest::default())
            .await
            .map_err(rpc_error)?;
        Ok(())
    }
    async fn set(&mut self, wallpaper: String, display: String) -> Result<(), UiError> {
        self.0
            .set_wallpaper(desktop::SetWallpaperRequest {
                lively_info_path: wallpaper,
                monitor_id: display,
                ..Default::default()
            })
            .await
            .map_err(rpc_error)?;
        Ok(())
    }
}
fn rpc_error(e: tonic::Status) -> UiError {
    UiError(e.to_string())
}
pub async fn restart(
    effects: &mut impl WallpaperEffects,
    key: &str,
    arrangement: i32,
) -> Result<(), UiError> {
    let categories = restart_categories(key);
    if categories.is_empty() {
        return Ok(());
    }
    let running = effects
        .running()
        .await?
        .into_iter()
        .filter(|w| categories.contains(&w.category))
        .collect::<Vec<_>>();
    if running.is_empty() {
        return Ok(());
    }
    // Do not silently accept an unusable snapshot after closing wallpapers.
    if running.iter().any(|w| w.screen.is_none()) {
        return Err(UiError("Running wallpaper has no display".into()));
    }
    for category in categories {
        effects.close_category(*category).await?;
    }
    for wallpaper in running {
        effects
            .set(
                wallpaper.lively_info_path,
                wallpaper.screen.expect("validated display").device_id,
            )
            .await?;
        if arrangement == 1 || arrangement == 2 {
            break;
        }
    }
    Ok(())
}
/// `WallpaperLayoutViewModel.UpdateWallpaperLayout`: after the arrangement
/// changed, close everything and set one wallpaper where the new layout needs it.
/// `running` is the list read before the change was saved.
pub async fn rearrange(
    effects: &mut impl WallpaperEffects,
    running: &[desktop::GetWallpapersResponse],
    previous: i32,
    current: i32,
    selected: &str,
    primary: &str,
) -> Result<(), UiError> {
    let Some(first) = running.first() else {
        return Ok(());
    };
    if previous == current {
        return Ok(());
    }
    effects.close_all().await?;
    let (wallpaper, display) = match (previous, current) {
        (0, 1 | 2) => (
            running
                .iter()
                .find(|w| w.screen.as_ref().is_some_and(|s| s.device_id == selected))
                .unwrap_or(first),
            primary,
        ),
        (1 | 2, 0) => (first, selected),
        (1 | 2, 1 | 2) => (first, primary),
        _ => return Err(UiError("Unsupported wallpaper arrangement".into())),
    };
    effects
        .set(wallpaper.lively_info_path.clone(), display.into())
        .await
}
pub trait DesktopIcons: Send {
    fn visible(&mut self, visible: bool) -> Result<(), UiError>;
}
pub fn apply_input(
    before: &SettingsModel,
    after: &SettingsModel,
    icons: &mut (impl DesktopIcons + ?Sized),
) -> Result<(), UiError> {
    if before.input_forward == after.input_forward {
        return Ok(());
    }
    if after.input_forward.0 == 2 {
        icons.visible(false)
    } else if before.input_forward.0 == 2 {
        icons.visible(true)
    } else {
        Ok(())
    }
}
pub struct WindowsDesktopIcons;
impl DesktopIcons for WindowsDesktopIcons {
    fn visible(&mut self, visible: bool) -> Result<(), UiError> {
        #[cfg(windows)]
        {
            use windows::{
                Win32::{
                    Foundation::{LPARAM, WPARAM},
                    UI::{
                        Shell::{SHELLSTATEA, SHGetSetSettings, SSF_HIDEICONS},
                        WindowsAndMessaging::*,
                    },
                },
                core::w,
            };
            // SAFETY: initialized SHELLSTATE and borrowed Explorer handles; this path
            // runs only after a real user edit. Tests inject a fake DesktopIcons.
            unsafe {
                let mut state = SHELLSTATEA::default();
                SHGetSetSettings(Some(&mut state), SSF_HIDEICONS, false);
                // fHideIcons is bit 12 in the first SHELLSTATE bitfield.
                if ((state._bitfield1 & (1 << 12)) == 0) == visible {
                    return Ok(());
                }
                let progman =
                    FindWindowW(w!("Progman"), None).map_err(|e| UiError(e.to_string()))?;
                let mut view =
                    FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), None).ok();
                let mut worker = None;
                while view.is_none() {
                    worker =
                        FindWindowExW(Some(GetDesktopWindow()), worker, w!("WorkerW"), None).ok();
                    let Some(parent) = worker else {
                        break;
                    };
                    view = FindWindowExW(Some(parent), None, w!("SHELLDLL_DefView"), None).ok();
                }
                let view = view.ok_or_else(|| UiError("Desktop icon view not found".into()))?;
                let mut receipt = 0;
                if SendMessageTimeoutW(
                    view,
                    WM_COMMAND,
                    WPARAM(0x7402),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    2000,
                    Some(&mut receipt),
                )
                .0 == 0
                {
                    return Err(UiError("Desktop icon command failed".into()));
                }
            }
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let _ = visible;
            Err(UiError("Desktop icons require Windows".into()))
        }
    }
}
