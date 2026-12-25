//! Small gRPC client helper for Windows Sandbox Part 2 verification scripts.
#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    use std::time::Duration;
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        anyhow::bail!(
            "usage: sandbox_rpc <get-settings|set-tray|set-language|set-theme|set-visualizer-device|preview|set-wallpaper> [arg]"
        );
    }
    let pipe = lively_ipc::default_pipe_name()?;
    lively_ipc::runtime()?.block_on(async {
        let ch = lively_ipc::connect(&pipe, Duration::from_secs(10)).await?;
        match args[0].as_str() {
            "get-settings" => {
                let mut client = lively_ipc::UserSettingsClient::new(ch);
                let s = client.get_settings(()).await?.into_inner();
                println!("sys_tray_icon={}", s.sys_tray_icon);
                println!("language={}", s.language);
                println!("application_theme={}", s.application_theme);
                println!("desktop_auto_wallpaper={}", s.desktop_auto_wallpaper);
            }
            "set-tray" => {
                let val: bool = args
                    .get(1)
                    .ok_or_else(|| anyhow::anyhow!("missing bool"))?
                    .parse()?;
                let mut client = lively_ipc::UserSettingsClient::new(ch);
                let mut s = client.get_settings(()).await?.into_inner();
                s.sys_tray_icon = val;
                client.set_settings(s).await?;
            }
            "set-language" => {
                let val = args.get(1).cloned().unwrap_or_default();
                let mut client = lively_ipc::UserSettingsClient::new(ch);
                let mut s = client.get_settings(()).await?.into_inner();
                s.language = val;
                client.set_settings(s).await?;
            }
            "set-visualizer-device" => {
                let mut client = lively_ipc::UserSettingsClient::new(ch);
                let mut s = client.get_settings(()).await?.into_inner();
                s.visualizer_audio_device_id = args.get(1).cloned().unwrap_or_default();
                client.set_settings(s).await?;
            }
            "set-number" => {
                let (Some(name), Some(value)) = (args.get(1), args.get(2)) else {
                    anyhow::bail!("usage: set-number <setting> <int>");
                };
                let value: i32 = value.parse()?;
                let mut client = lively_ipc::UserSettingsClient::new(ch);
                let mut s = client.get_settings(()).await?.into_inner();
                *match name.as_str() {
                    "taskbar" => &mut s.system_taskbar_theme,
                    "arrangement" => &mut s.wallpaper_arrangement,
                    "input" => &mut s.input_forward,
                    "screensaver-type" => &mut s.screensaver_type,
                    "picture-player" => &mut s.picture_player,
                    other => anyhow::bail!("unknown setting: {other}"),
                } = value;
                client.set_settings(s).await?;
            }
            "set-theme" => {
                let val: i32 = args
                    .get(1)
                    .ok_or_else(|| anyhow::anyhow!("missing theme int"))?
                    .parse()?;
                let mut client = lively_ipc::UserSettingsClient::new(ch);
                let mut s = client.get_settings(()).await?.into_inner();
                s.application_theme = val;
                client.set_settings(s).await?;
            }
            "preview" => {
                let dir = args
                    .get(1)
                    .ok_or_else(|| anyhow::anyhow!("missing dir"))?
                    .clone();
                let mut client = lively_ipc::WinDesktopCoreClient::new(ch);
                client
                    .preview_wallpaper(lively_ipc::desktop::PreviewWallpaperRequest {
                        lively_info_path: dir,
                    })
                    .await?;
            }
            "set-wallpaper" => {
                let dir = args
                    .get(1)
                    .ok_or_else(|| anyhow::anyhow!("missing dir"))?
                    .clone();
                let monitor = args.get(2).cloned().unwrap_or_default();
                let mut client = lively_ipc::WinDesktopCoreClient::new(ch);
                #[allow(deprecated)]
                let req = lively_ipc::desktop::SetWallpaperRequest {
                    lively_info_path: dir,
                    monitor_id: monitor,
                    r#type: 0,
                };
                client.set_wallpaper(req).await?;
            }
            "check-update" => {
                let mut client = lively_ipc::AppUpdaterClient::new(ch);
                client.check_update(()).await?;
                let st = client.get_update_status(()).await?.into_inner();
                println!("status={}", st.status);
                println!("version={}", st.version);
                println!("file_name={}", st.file_name);
            }
            "get-update-status" => {
                let mut client = lively_ipc::AppUpdaterClient::new(ch);
                let st = client.get_update_status(()).await?.into_inner();
                println!("status={}", st.status);
                println!("version={}", st.version);
            }
            "create-wallpaper" => {
                let file_path = args
                    .get(1)
                    .ok_or_else(|| anyhow::anyhow!("missing file_path"))?
                    .clone();
                let kind: i32 = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(5);
                let mut client = lively_ipc::WinDesktopCoreClient::new(ch);
                let resp = client
                    .create_wallpaper(lively_ipc::desktop::CreateWallpaperRequest {
                        file_path,
                        category: kind,
                        arguments: String::new(),
                    })
                    .await?
                    .into_inner();
                println!("is_success={}", resp.is_success);
                println!("lively_info_path={}", resp.lively_info_path);
            }
            "automation" => {
                let mut client = lively_ipc::CommandsClient::new(ch);
                client
                    .automation_command(lively_ipc::commands::AutomationCommandRequest {
                        args: args[1..].to_vec(),
                    })
                    .await?;
            }
            "close-all" => {
                let mut client = lively_ipc::WinDesktopCoreClient::new(ch);
                #[allow(deprecated)]
                let req = lively_ipc::desktop::CloseAllWallpapersRequest { terminate: true };
                client.close_all_wallpapers(req).await?;
            }
            other => anyhow::bail!("unknown subcommand: {other}"),
        }
        Ok(())
    })
}
