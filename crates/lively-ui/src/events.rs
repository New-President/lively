//! The core's change streams (RPC-21): one blocked thread, no polling.
use crate::UiError;
use lively_ipc as ipc;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreEvent {
    /// The running wallpapers changed.
    Wallpapers,
    Displays,
    /// The core finished an update check.
    Update,
    /// Setting or running a wallpaper failed.
    Error {
        category: i32,
        message: String,
    },
    /// The streams ended: the core is gone.
    Disconnected,
}

/// The upstream exception type shown under an error's message.
pub fn error_name(category: i32) -> &'static str {
    match category {
        0 => "WorkerWException",
        1 => "WallpaperNotFoundException",
        2 => "WallpaperPluginException",
        3 => "WallpaperPluginNotFoundException",
        4 => "WallpaperPluginMediaCodecException",
        5 => "WallpaperNotAllowedException",
        6 => "ScreenNotFoundException",
        8 => "WallpaperWebView2NotFoundException",
        9 => "WallpaperFileException",
        _ => "Exception",
    }
}

/// Dropping this closes the streams and joins the thread.
pub struct Listener {
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Subscribe to the core at `pipe`. `ready` is reported through the first
/// `Ok`; `dispatch` returning `false` ends the subscription.
pub fn listen(
    pipe: String,
    mut dispatch: impl FnMut(CoreEvent) -> bool + Send + 'static,
) -> Result<Listener, UiError> {
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let thread = std::thread::Builder::new()
        .name("lively-ui-events".into())
        .spawn(move || {
            let Ok(runtime) = ipc::runtime() else {
                dispatch(CoreEvent::Disconnected);
                return;
            };
            runtime.block_on(async {
                tokio::select! {
                    _ = stopped => {}
                    result = subscribe(&pipe, &mut dispatch) => {
                        if result.is_err() {
                            dispatch(CoreEvent::Disconnected);
                        }
                    }
                }
            });
        })
        .map_err(|e| UiError(e.to_string()))?;
    Ok(Listener {
        stop: Some(stop),
        thread: Some(thread),
    })
}

/// `Ok` when the receiver wants no more events, `Err` when the core is gone.
async fn subscribe(
    pipe: &str,
    dispatch: &mut (impl FnMut(CoreEvent) -> bool + Send),
) -> Result<(), tonic::Status> {
    let channel = ipc::connect(pipe, Duration::from_secs(3))
        .await
        .map_err(|e| tonic::Status::unavailable(e.to_string()))?;
    let mut desktop = ipc::WinDesktopCoreClient::new(channel.clone());
    let mut wallpapers = desktop.subscribe_wallpaper_changed(()).await?.into_inner();
    let mut errors = desktop.subscribe_wallpaper_error(()).await?.into_inner();
    let mut displays = ipc::DisplayManagerClient::new(channel.clone())
        .subscribe_display_changed(())
        .await?
        .into_inner();
    let mut updates = ipc::AppUpdaterClient::new(channel)
        .subscribe_update_checked(())
        .await?
        .into_inner();
    let gone = || tonic::Status::unavailable("core stream ended");
    loop {
        let event = tokio::select! {
            item = wallpapers.message() => item?.map(|()| CoreEvent::Wallpapers),
            item = displays.message() => item?.map(|()| CoreEvent::Displays),
            item = updates.message() => item?.map(|()| CoreEvent::Update),
            item = errors.message() => item?.map(|error| CoreEvent::Error {
                category: error.error,
                message: error.error_msg,
            }),
        };
        if !dispatch(event.ok_or_else(gone)?) {
            return Ok(());
        }
    }
}
