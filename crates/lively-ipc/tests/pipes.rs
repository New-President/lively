#![cfg(windows)]
use lively_ipc::*;
use std::{pin::Pin, time::Duration};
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
        let args = request.into_inner().args;
        ARGS.with(|last| last.borrow_mut().clone_from(&args));
        match args.first().map(String::as_str) {
            Some("fail") => Err(Status::cancelled("wallpaper was closed while loading")),
            Some("hang") => std::future::pending().await,
            _ => Ok(Response::new(())),
        }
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
        Ok(Response::new(Default::default()))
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
        Ok(Response::new(Default::default()))
    }
    async fn set_settings(
        &self,
        _: Request<settings::SettingsDataModel>,
    ) -> Result<Response<()>, Status> {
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
        Ok(Response::new(Default::default()))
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
        _: Request<desktop::CreateWallpaperRequest>,
    ) -> Result<Response<desktop::CreateWallpaperResponse>, Status> {
        Ok(Response::new(Default::default()))
    }
}
fn name() -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    format!(
        r"\\.\pipe\Grpc_LIVELY-RS:test:{}:{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}
fn start(
    name: &str,
) -> (
    tokio::sync::oneshot::Sender<()>,
    tokio::task::JoinHandle<()>,
) {
    let listener = PipeListener::bind(name).unwrap();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        ServerBuilder {
            commands: Mock,
            display: Mock,
            settings: Mock,
            update: Mock,
            desktop: Mock,
        }
        .serve(listener, async {
            let _ = rx.await;
        })
        .await
        .unwrap();
    });
    (tx, task)
}
#[tokio::test(flavor = "current_thread")]
#[allow(deprecated, unused_variables, unused_mut)]
async fn every_method_and_stream() {
    let name = name();
    let (stop, task) = start(&name);
    let channel = connect(name, Duration::from_secs(2)).await.unwrap();
    commands::commands_service_client::CommandsServiceClient::new(channel.clone())
        .show_ui(())
        .await
        .unwrap()
        .into_inner();
    commands::commands_service_client::CommandsServiceClient::new(channel.clone())
        .close_ui(())
        .await
        .unwrap()
        .into_inner();
    commands::commands_service_client::CommandsServiceClient::new(channel.clone())
        .restart_ui(())
        .await
        .unwrap()
        .into_inner();
    commands::commands_service_client::CommandsServiceClient::new(channel.clone())
        .show_debugger(())
        .await
        .unwrap()
        .into_inner();
    commands::commands_service_client::CommandsServiceClient::new(channel.clone())
        .screensaver(commands::ScreensaverRequest::default())
        .await
        .unwrap()
        .into_inner();
    commands::commands_service_client::CommandsServiceClient::new(channel.clone())
        .shut_down(())
        .await
        .unwrap()
        .into_inner();
    commands::commands_service_client::CommandsServiceClient::new(channel.clone())
        .automation_command(commands::AutomationCommandRequest::default())
        .await
        .unwrap()
        .into_inner();
    commands::commands_service_client::CommandsServiceClient::new(channel.clone())
        .save_rect_ui(())
        .await
        .unwrap()
        .into_inner();
    commands::commands_service_client::CommandsServiceClient::new(channel.clone())
        .restart_ui_with_args(commands::RestartRequest::default())
        .await
        .unwrap()
        .into_inner();
    display::display_service_client::DisplayServiceClient::new(channel.clone())
        .get_screens(())
        .await
        .unwrap()
        .into_inner();
    display::display_service_client::DisplayServiceClient::new(channel.clone())
        .get_virtual_screen_bounds(())
        .await
        .unwrap()
        .into_inner();
    let mut response = display::display_service_client::DisplayServiceClient::new(channel.clone())
        .subscribe_display_changed(())
        .await
        .unwrap()
        .into_inner();
    assert!(response.message().await.unwrap().is_some());
    drop(response);
    settings::settings_service_client::SettingsServiceClient::new(channel.clone())
        .get_settings(())
        .await
        .unwrap()
        .into_inner();
    settings::settings_service_client::SettingsServiceClient::new(channel.clone())
        .set_settings(settings::SettingsDataModel::default())
        .await
        .unwrap()
        .into_inner();
    settings::settings_service_client::SettingsServiceClient::new(channel.clone())
        .get_app_rules_settings(())
        .await
        .unwrap()
        .into_inner();
    settings::settings_service_client::SettingsServiceClient::new(channel.clone())
        .set_app_rules_settings(settings::AppRulesSettings::default())
        .await
        .unwrap()
        .into_inner();
    update::update_service_client::UpdateServiceClient::new(channel.clone())
        .check_update(())
        .await
        .unwrap()
        .into_inner();
    update::update_service_client::UpdateServiceClient::new(channel.clone())
        .get_update_status(())
        .await
        .unwrap()
        .into_inner();
    update::update_service_client::UpdateServiceClient::new(channel.clone())
        .start_update(())
        .await
        .unwrap()
        .into_inner();
    let mut response = update::update_service_client::UpdateServiceClient::new(channel.clone())
        .subscribe_update_checked(())
        .await
        .unwrap()
        .into_inner();
    assert!(response.message().await.unwrap().is_some());
    drop(response);
    update::update_service_client::UpdateServiceClient::new(channel.clone())
        .get_latest_release(update::GetLatestReleaseRequest::default())
        .await
        .unwrap()
        .into_inner();
    update::update_service_client::UpdateServiceClient::new(channel.clone())
        .switch_release_channel(update::SwitchReleaseChannelRequest::default())
        .await
        .unwrap()
        .into_inner();
    desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .set_wallpaper(desktop::SetWallpaperRequest::default())
        .await
        .unwrap()
        .into_inner();
    let mut response = desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .get_wallpapers(())
        .await
        .unwrap()
        .into_inner();
    assert!(response.message().await.unwrap().is_some());
    drop(response);
    desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .preview_wallpaper(desktop::PreviewWallpaperRequest::default())
        .await
        .unwrap()
        .into_inner();
    desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .close_all_wallpapers(desktop::CloseAllWallpapersRequest::default())
        .await
        .unwrap()
        .into_inner();
    desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .close_wallpaper_monitor(desktop::CloseWallpaperMonitorRequest::default())
        .await
        .unwrap()
        .into_inner();
    desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .close_wallpaper_library(desktop::CloseWallpaperLibraryRequest::default())
        .await
        .unwrap()
        .into_inner();
    desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .close_wallpaper_category(desktop::CloseWallpaperCategoryRequest::default())
        .await
        .unwrap()
        .into_inner();
    let mut response = desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .subscribe_wallpaper_changed(())
        .await
        .unwrap()
        .into_inner();
    assert!(response.message().await.unwrap().is_some());
    drop(response);
    let mut response = desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .subscribe_wallpaper_error(())
        .await
        .unwrap()
        .into_inner();
    assert!(response.message().await.unwrap().is_some());
    drop(response);
    let mut response = desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .subscribe_update_wallpaper(())
        .await
        .unwrap()
        .into_inner();
    assert!(response.message().await.unwrap().is_some());
    drop(response);
    desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .send_message_wallpaper(desktop::WallpaperMessageRequest::default())
        .await
        .unwrap()
        .into_inner();
    desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .get_core_stats(())
        .await
        .unwrap()
        .into_inner();
    desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .take_screenshot(desktop::WallpaperScreenshotRequest::default())
        .await
        .unwrap()
        .into_inner();
    desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .edit_wallpaper(desktop::EditWallpaperRequest::default())
        .await
        .unwrap()
        .into_inner();
    desktop::desktop_service_client::DesktopServiceClient::new(channel.clone())
        .create_wallpaper(desktop::CreateWallpaperRequest::default())
        .await
        .unwrap()
        .into_inner();
    drop(channel);
    stop.send(()).unwrap();
    task.await.unwrap();
}
#[tokio::test(flavor = "current_thread")]
async fn concurrent_clients_and_restart() {
    let name = name();
    for _ in 0..2 {
        let (stop, task) = start(&name);
        let mut clients = Vec::new();
        for _ in 0..24 {
            let name = name.clone();
            clients.push(tokio::spawn(async move {
                let channel = connect(name, Duration::from_secs(3)).await.unwrap();
                CommandsClient::new(channel).show_ui(()).await.unwrap();
            }));
        }
        for client in clients {
            client.await.unwrap();
        }
        stop.send(()).unwrap();
        task.await.unwrap();
    }
}
#[tokio::test(flavor = "current_thread")]
async fn missing_core_is_bounded() {
    let now = std::time::Instant::now();
    let error = connect(name(), Duration::from_millis(100))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("core is not running"));
    assert!(now.elapsed() < Duration::from_secs(2));
}
#[test]
fn upstream_schemas_are_unchanged() {
    // FNV-1a of upstream's files with plain line feeds.
    for (schema, expected) in [
        (
            include_str!("../proto/commands.proto"),
            0x27e7_8376_3d60_240f_u64,
        ),
        (
            include_str!("../proto/display.proto"),
            0x7192_46a7_b06d_db80_u64,
        ),
        (
            include_str!("../proto/settings.proto"),
            0xbc58_2609_e3d6_d470_u64,
        ),
        (
            include_str!("../proto/update.proto"),
            0x2eb9_6c12_c654_63fe_u64,
        ),
        (
            include_str!("../proto/wallpaper.proto"),
            0xd64f_e165_0fea_bfb2_u64,
        ),
    ] {
        let hash = schema
            .bytes()
            .filter(|byte| *byte != b'\r')
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            });
        assert_eq!(hash, expected, "{schema}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn single_instance_race() {
    let name = name();
    let mut contenders = Vec::new();
    for _ in 0..32 {
        let name = name.clone();
        contenders.push(tokio::spawn(async move { PipeListener::bind(name) }));
    }
    let mut winners = Vec::new();
    for contender in contenders {
        match contender.await.unwrap() {
            Ok(listener) => winners.push(listener),
            Err(error) => assert_eq!(error.raw_os_error(), Some(5)),
        }
    }
    assert_eq!(winners.len(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn idle_connected_thread_cpu() {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentThread, GetThreadTimes},
    };
    fn cpu() -> u64 {
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        // SAFETY: pseudo handle is valid and all output FILETIMEs are writable.
        unsafe {
            assert_ne!(
                GetThreadTimes(
                    GetCurrentThread(),
                    &mut creation,
                    &mut exit,
                    &mut kernel,
                    &mut user
                ),
                0
            );
        }
        ((kernel.dwHighDateTime as u64) << 32 | kernel.dwLowDateTime as u64)
            + ((user.dwHighDateTime as u64) << 32 | user.dwLowDateTime as u64)
    }
    let name = name();
    let (stop, task) = start(&name);
    let channel = connect(name, Duration::from_secs(2)).await.unwrap();
    CommandsClient::new(channel.clone())
        .show_ui(())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    // Windows charges a whole 15.6 ms tick to the thread that is running when it ends, so one
    // window can blame an idle thread on a busy machine. A polling thread is charged in all.
    let mut charged = Vec::new();
    for _ in 0..5 {
        let before = cpu();
        tokio::time::sleep(Duration::from_secs(1)).await;
        charged.push(cpu() - before);
        if charged.last() == Some(&0) {
            break;
        }
    }
    assert_eq!(charged.last(), Some(&0), "idle IPC thread used {charged:?}");
    drop(channel);
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn dropping_subscription_cancels_server_stream() {
    let name = name();
    let (stop, task) = start(&name);
    let channel = connect(name, Duration::from_secs(2)).await.unwrap();
    let mut stream = DisplayManagerClient::new(channel.clone())
        .subscribe_display_changed(())
        .await
        .unwrap()
        .into_inner();
    assert!(stream.message().await.unwrap().is_some());
    assert_eq!(LIVE.with(|count| count.get()), 1);
    drop(stream);
    tokio::time::timeout(Duration::from_secs(2), async {
        while LIVE.with(|count| count.get()) != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    drop(channel);
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn retained_channel_reconnects_after_restart() {
    let name = name();
    let (stop, task) = start(&name);
    let channel = connect(name.clone(), Duration::from_secs(2)).await.unwrap();
    CommandsClient::new(channel.clone())
        .show_ui(())
        .await
        .unwrap();
    stop.send(()).unwrap();
    task.await.unwrap();
    let (stop, task) = start(&name);
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            if CommandsClient::new(channel.clone())
                .show_ui(())
                .await
                .is_ok()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    drop(channel);
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn forwarding_and_empty_launch_arguments() {
    let name = name();
    let (stop, task) = start(&name);
    assert!(matches!(
        become_or_forward(name.clone(), vec![], Duration::from_secs(2))
            .await
            .unwrap(),
        Instance::Forwarded
    ));
    ARGS.with(|args| assert_eq!(*args.borrow(), ["--showApp", "true"]));
    assert!(matches!(
        become_or_forward(
            name,
            vec![
                "setwp".into(),
                "--file".into(),
                r"C:\wallpaper with spaces\雪.html".into()
            ],
            Duration::from_secs(2)
        )
        .await
        .unwrap(),
        Instance::Forwarded
    ));
    ARGS.with(|args| {
        assert_eq!(
            *args.borrow(),
            ["setwp", "--file", r"C:\wallpaper with spaces\雪.html"]
        )
    });
    stop.send(()).unwrap();
    task.await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn a_command_that_fails_or_takes_long_is_forwarded() {
    let name = name();
    let (stop, task) = start(&name);
    for word in ["fail", "hang"] {
        assert!(matches!(
            become_or_forward(name.clone(), vec![word.into()], Duration::from_millis(500))
                .await
                .unwrap(),
            Instance::Forwarded
        ));
        ARGS.with(|args| assert_eq!(*args.borrow(), [word]));
    }
    let _ = stop.send(());
    task.await.unwrap();
}
