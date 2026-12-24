#![cfg(windows)]
use lively_ipc::*;
use std::pin::Pin;
use tokio_stream::Stream;
use tonic::{Request, Response, Status};
thread_local! { static LIVE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        LIVE.with(|count| count.set(count.get() - 1));
    }
}
#[derive(Clone)]
struct Mock;
static ROOT: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
static SETTINGS: std::sync::Mutex<Option<settings::SettingsDataModel>> =
    std::sync::Mutex::new(None);
thread_local! { static ARGS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) }; }
type Events<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;
#[tonic::async_trait]
impl commands::commands_service_server::CommandsService for Mock {
    async fn show_ui(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn close_ui(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn restart_ui(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn show_debugger(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn screensaver(
        &self,
        _: Request<commands::ScreensaverRequest>,
    ) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn shut_down(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn automation_command(
        &self,
        request: Request<commands::AutomationCommandRequest>,
    ) -> Result<Response<()>, Status> {
        ARGS.with(|args| *args.borrow_mut() = request.into_inner().args);
        Ok(Response::new(()))
    }
    async fn save_rect_ui(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn restart_ui_with_args(
        &self,
        _: Request<commands::RestartRequest>,
    ) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
}
#[tonic::async_trait]
impl display::display_service_server::DisplayService for Mock {
    async fn get_screens(
        &self,
        _: Request<()>,
    ) -> Result<Response<display::GetScreensResponse>, Status> {
        Ok(Response::new(display::GetScreensResponse {
            screens: vec![
                display::ScreenData {
                    device_id: "test-display-1".into(),
                    display_name: "1: Test display".into(),
                    is_primary: true,
                    ..Default::default()
                },
                display::ScreenData {
                    device_id: "test-display-2".into(),
                    display_name: "2: Test display".into(),
                    ..Default::default()
                },
            ],
        }))
    }
    async fn get_virtual_screen_bounds(
        &self,
        _: Request<()>,
    ) -> Result<Response<display::Rectangle>, Status> {
        Ok(Response::new(Default::default()))
    }
    type SubscribeDisplayChangedStream = Events<()>;
    async fn subscribe_display_changed(
        &self,
        _: Request<()>,
    ) -> Result<Response<Self::SubscribeDisplayChangedStream>, Status> {
        LIVE.with(|count| count.set(count.get() + 1));
        let guard = Guard;
        Ok(Response::new(Box::pin(
            async_stream::stream! { let _guard=guard; yield Ok(()); std::future::pending::<()>().await; },
        )))
    }
}
#[tonic::async_trait]
impl settings::settings_service_server::SettingsService for Mock {
    async fn get_settings(
        &self,
        _: Request<()>,
    ) -> Result<Response<settings::SettingsDataModel>, Status> {
        Ok(Response::new(
            SETTINGS.lock().unwrap().clone().unwrap_or_default(),
        ))
    }
    async fn set_settings(
        &self,
        request: Request<settings::SettingsDataModel>,
    ) -> Result<Response<()>, Status> {
        *SETTINGS.lock().unwrap() = Some(request.into_inner());
        Ok(Response::new(()))
    }
    async fn get_app_rules_settings(
        &self,
        _: Request<()>,
    ) -> Result<Response<settings::AppRulesSettings>, Status> {
        Ok(Response::new(Default::default()))
    }
    async fn set_app_rules_settings(
        &self,
        _: Request<settings::AppRulesSettings>,
    ) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
}
#[tonic::async_trait]
impl update::update_service_server::UpdateService for Mock {
    async fn check_update(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn get_update_status(
        &self,
        _: Request<()>,
    ) -> Result<Response<update::UpdateResponse>, Status> {
        Ok(Response::new(Default::default()))
    }
    async fn start_update(&self, _: Request<()>) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    type SubscribeUpdateCheckedStream = Events<()>;
    async fn subscribe_update_checked(
        &self,
        _: Request<()>,
    ) -> Result<Response<Self::SubscribeUpdateCheckedStream>, Status> {
        Ok(Response::new(Box::pin(tokio_stream::iter([Ok(())]))))
    }
    async fn get_latest_release(
        &self,
        _: Request<update::GetLatestReleaseRequest>,
    ) -> Result<Response<update::GetLatestReleaseResponse>, Status> {
        Ok(Response::new(Default::default()))
    }
    async fn switch_release_channel(
        &self,
        _: Request<update::SwitchReleaseChannelRequest>,
    ) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
}
#[tonic::async_trait]
impl desktop::desktop_service_server::DesktopService for Mock {
    async fn set_wallpaper(
        &self,
        _: Request<desktop::SetWallpaperRequest>,
    ) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    type GetWallpapersStream = Events<desktop::GetWallpapersResponse>;
    async fn get_wallpapers(
        &self,
        _: Request<()>,
    ) -> Result<Response<Self::GetWallpapersStream>, Status> {
        Ok(Response::new(Box::pin(tokio_stream::iter([Ok(
            Default::default(),
        )]))))
    }
    async fn preview_wallpaper(
        &self,
        _: Request<desktop::PreviewWallpaperRequest>,
    ) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn close_all_wallpapers(
        &self,
        _: Request<desktop::CloseAllWallpapersRequest>,
    ) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn close_wallpaper_monitor(
        &self,
        _: Request<desktop::CloseWallpaperMonitorRequest>,
    ) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn close_wallpaper_library(
        &self,
        _: Request<desktop::CloseWallpaperLibraryRequest>,
    ) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn close_wallpaper_category(
        &self,
        _: Request<desktop::CloseWallpaperCategoryRequest>,
    ) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    type SubscribeWallpaperChangedStream = Events<()>;
    async fn subscribe_wallpaper_changed(
        &self,
        _: Request<()>,
    ) -> Result<Response<Self::SubscribeWallpaperChangedStream>, Status> {
        Ok(Response::new(Box::pin(tokio_stream::iter([Ok(())]))))
    }
    type SubscribeWallpaperErrorStream = Events<desktop::WallpaperErrorResponse>;
    async fn subscribe_wallpaper_error(
        &self,
        _: Request<()>,
    ) -> Result<Response<Self::SubscribeWallpaperErrorStream>, Status> {
        Ok(Response::new(Box::pin(tokio_stream::iter([Ok(
            Default::default(),
        )]))))
    }
    type SubscribeUpdateWallpaperStream = Events<desktop::UpdateWallpaperResponse>;
    async fn subscribe_update_wallpaper(
        &self,
        _: Request<()>,
    ) -> Result<Response<Self::SubscribeUpdateWallpaperStream>, Status> {
        Ok(Response::new(Box::pin(tokio_stream::iter([Ok(
            Default::default(),
        )]))))
    }
    async fn send_message_wallpaper(
        &self,
        _: Request<desktop::WallpaperMessageRequest>,
    ) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn get_core_stats(
        &self,
        _: Request<()>,
    ) -> Result<Response<desktop::GetCoreStatsResponse>, Status> {
        Ok(Response::new(desktop::GetCoreStatsResponse {
            is_core_initialized: true,
            ..Default::default()
        }))
    }
    async fn take_screenshot(
        &self,
        _: Request<desktop::WallpaperScreenshotRequest>,
    ) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    async fn edit_wallpaper(
        &self,
        _: Request<desktop::EditWallpaperRequest>,
    ) -> Result<Response<desktop::EditWallpaperResponse>, Status> {
        Ok(Response::new(Default::default()))
    }
    async fn create_wallpaper(
        &self,
        request: Request<desktop::CreateWallpaperRequest>,
    ) -> Result<Response<desktop::CreateWallpaperResponse>, Status> {
        let request = request.into_inner();
        let root = ROOT
            .get()
            .ok_or_else(|| Status::internal("mock library unavailable"))?;
        let folder =
            lively_common::file_util::next_available_filename(&root.join("Imported wallpaper"));
        let factory = lively_common::factories::WallpaperLibraryFactory {
            paths: lively_common::CommonPaths::for_identity(
                lively_common::Identity::Rust,
                root,
                root.join("temp"),
            ),
        };
        factory
            .create_wallpaper_package(
                &request.file_path,
                &folder,
                lively_models::WallpaperType(request.category),
                Some(request.arguments),
            )
            .map_err(|e| Status::internal(e.to_string()))?;
        Ok(Response::new(desktop::CreateWallpaperResponse {
            is_success: true,
            lively_info_path: folder.to_string_lossy().into_owned(),
            error: None,
        }))
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pipe = std::env::args()
        .nth(1)
        .ok_or("pass an explicit test pipe name")?;
    if !pipe.starts_with(r"\\.\pipe\Grpc_LIVELY-RS:test:") {
        return Err("requires isolated test pipe".into());
    }
    let root = std::env::temp_dir().join(format!("lively-ui-mock-{}", std::process::id()));
    std::fs::create_dir_all(&root)?;
    ROOT.set(root.clone())
        .map_err(|_| "mock root already set")?;
    let factory = lively_common::factories::WallpaperLibraryFactory {
        paths: lively_common::CommonPaths::for_identity(
            lively_common::Identity::Rust,
            &root,
            root.join("temp"),
        ),
    };
    for index in 1..=100 {
        factory.create_wallpaper_package(
            &format!("https://example.invalid/wallpaper-{index}"),
            &root.join(format!("wallpaper-{index}")),
            lively_models::WallpaperType::url,
            None,
        )?;
    }
    let defaults = lively_models::SettingsModel {
        wallpaper_dir: Some(root.to_string_lossy().into_owned()),
        ..Default::default()
    };
    *SETTINGS.lock().unwrap() = Some(lively_ui::worker::settings_wire::to_wire(
        &defaults,
        &settings::SettingsDataModel::default(),
    ));
    println!("Mock core on {pipe}; no desktop effects");
    runtime()?.block_on(async {
        // The pipe needs the running runtime.
        let listener = PipeListener::bind(&pipe)?;
        ServerBuilder {
            commands: Mock,
            display: Mock,
            settings: Mock,
            update: Mock,
            desktop: Mock,
        }
        .serve(listener, std::future::pending())
        .await?;
        Ok(())
    })
}
